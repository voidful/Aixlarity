import 'dart:convert';
import 'dart:io' show Platform;
import 'package:cupertino_http/cupertino_http.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:http/http.dart' as http;
import 'model.dart';

const relayOrigin = String.fromEnvironment('AIXLARITY_API', defaultValue: 'https://mobile.aixlarity.com');

abstract interface class Vault {
  Future<String?> load();
  Future<void> save(String? value);
}

class SecureVault implements Vault {
  static const _storage = FlutterSecureStorage(
    iOptions: IOSOptions(accessibility: KeychainAccessibility.unlocked_this_device),
  );
  static const _key = 'app.session.v1';

  @override
  Future<String?> load() => _storage.read(key: _key);

  @override
  Future<void> save(String? value) =>
      value == null ? _storage.delete(key: _key) : _storage.write(key: _key, value: value);
}

class Relay {
  // Use iOS URLSession for system TLS. A shared cache could show an old
  // command result after sign-out. Authentication uses bearer tokens only.
  static http.Client _platformClient() {
    if (!Platform.isIOS) return http.Client();
    final config = URLSessionConfiguration.ephemeralSessionConfiguration()
      ..cache = null
      ..httpShouldSetCookies = false
      ..timeoutIntervalForRequest = const Duration(seconds: 15);
    return CupertinoClient.fromSessionConfiguration(config);
  }

  late final http.Client _client;
  final Uri _base;
  Relay({http.Client? client, String origin = relayOrigin}) : _base = Uri.parse(origin) {
    final local =
        kDebugMode && _base.scheme == 'http' && {'localhost', '127.0.0.1', '::1'}.contains(_base.host);
    if ((_base.scheme != 'https' && !local) ||
        _base.host.isEmpty ||
        _base.userInfo.isNotEmpty ||
        _base.hasQuery ||
        _base.hasFragment ||
        (_base.path.isNotEmpty && _base.path != '/')) {
      throw const Failure('configuration');
    }
    _client = client ?? _platformClient();
  }

  void close() => _client.close();

  Future<Json> call(
    String method,
    String route, {
    String? token,
    Json? body,
    Map<String, String>? query,
  }) async {
    try {
      final request = http.Request(method, _base.replace(path: '/v1/$route', queryParameters: query))
        // Never forward a bearer token, OTP or purchase proof to a redirect.
        ..followRedirects = false
        ..headers['Accept'] = 'application/json';
      if (token != null) request.headers['Authorization'] = 'Bearer $token';
      if (body != null) {
        request.headers['Content-Type'] = 'application/json';
        request.bodyBytes = utf8.encode(jsonEncode(body));
      }
      final response = await _client
          .send(request)
          .then(http.Response.fromStream)
          .timeout(const Duration(seconds: 15));
      final json = jsonDecode(utf8.decode(response.bodyBytes)) as Json;
      if (response.statusCode < 200 || response.statusCode >= 300 || json.containsKey('error')) {
        throw Failure(json['error'] as String? ?? 'unavailable');
      }
      return json;
    } on Failure {
      rethrow;
    } catch (_) {
      // Never expose HTTP exceptions, response bodies or bearer headers.
      throw const Failure('unavailable');
    }
  }

  Future<void> ok(String method, String route, {String? token, Json? body}) async {
    if ((await call(method, route, token: token, body: body))['ok'] != true) {
      throw const Failure('unavailable');
    }
  }

  Future<Snapshot> me(String token) async {
    final data = await call('GET', 'me', token: token);
    final owner = Account.parse(data['account'] as Json);
    // During rollout an older relay can still send a full snapshot. Keep
    // only the fields this plan can display, even if the response has more.
    final detailed = owner.entitled;
    return (
      account: owner,
      devices: [
        for (final (index, row) in (data['devices'] as List).indexed)
          Device.parse(row as Json, details: detailed, visible: detailed || index == 0),
      ],
    );
  }

  static String deviceRoute(String id) {
    if (!RegExp(r'^[a-zA-Z0-9_-]{1,128}$').hasMatch(id)) throw const Failure('unavailable');
    return 'devices/$id';
  }
}
