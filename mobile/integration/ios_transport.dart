// Run this entry point on a disposable iOS simulator with the local Worker
// listening on port 8787. Host tests use a different HTTP stack from iOS.
import 'dart:io';

import 'package:aixlarity_mobile/model.dart';
import 'package:aixlarity_mobile/relay.dart';
import 'package:aixlarity_mobile/session.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  if (!kDebugMode || !Platform.isIOS) {
    throw StateError('Use a fresh debug iOS simulator');
  }
  // Never displace an existing session, even on a simulator.
  final vault = SecureVault();
  if (await vault.load() != null) throw StateError('Simulator account already in use');
  final phone = Session(Relay(origin: 'http://127.0.0.1:8787'), vault);
  try {
    await phone.start();
    await phone.config();
    final signup = await phone.register();
    final code = signup['recovery'] as String;
    await phone.signIn(signup);
    final id = phone.account!.id;
    if (!phone.connected || await vault.load() == null) throw StateError('Sign-in failed');
    await phone.end();
    if (phone.error != null || await vault.load() != null) throw StateError('Logout failed');
    await phone.authenticate(code: code);
    if (!phone.connected || phone.account?.id != id) throw StateError('Recovery failed');
    await phone.end(confirm: code);
    if (phone.signedIn || await vault.load() != null) throw StateError('Deletion failed');
    await checkRedirect();
    debugPrint('Aixlarity iOS transport passed');
  } on Failure catch (error) {
    // A failure may contain a sensitive response. Only report its category.
    debugPrint('Aixlarity iOS transport failed: ${error.code}');
    rethrow;
  } finally {
    phone.dispose();
  }
}

Future<void> checkRedirect() async {
  final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
  final origin = 'http://127.0.0.1:${server.port}';
  final client = Relay(origin: origin);
  final paths = <String>[];
  server.listen((request) async {
    paths.add(request.uri.path);
    await request.drain<void>();
    if (paths.length == 1) {
      request.response.statusCode = HttpStatus.temporaryRedirect;
      request.response.headers.set(HttpHeaders.locationHeader, '$origin/other');
    }
    request.response.write('{"ok":true}');
    await request.response.close();
  });
  try {
    await client.ok('POST', 'test', token: 'test-only', body: {'code': 'dummy'});
    throw StateError('Redirect unexpectedly succeeded');
  } on Failure {
    // A network error before reaching the server must not pass this test.
    if (!listEquals(paths, ['/v1/test'])) throw StateError('Unexpected request count');
  } finally {
    client.close();
    await server.close(force: true);
  }
}
