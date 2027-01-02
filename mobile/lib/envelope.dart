// The shared secret goes straight from the phone to its owner's computer
// as part of a one-time pairing code. Only the public tag reaches the relay.
import 'dart:convert';
import 'package:cryptography/cryptography.dart';
import 'package:flutter/foundation.dart' show visibleForTesting;
import 'model.dart';

String _encoded(List<int> bytes) => base64Url.encode(bytes).replaceAll('=', '');

const requestLimit = 4095;
int requestBytes(String text) => utf8.encode(text.trim()).length;

class RequestKey {
  static final _aes = AesGcm.with128bits();
  final String tag;
  final String _seed;
  const RequestKey._(this.tag, this._seed);

  static Future<RequestKey> generate() async {
    final key = await _aes.newSecretKey();
    try {
      return restore(_encoded(await key.extractBytes()));
    } finally {
      key.destroy();
    }
  }

  static Future<RequestKey> restore(String seed) async {
    if (!RegExp(r'^[A-Za-z0-9_-]{22}$').hasMatch(seed)) throw const Failure('storage');
    final raw = base64Url.decode(base64Url.normalize(seed));
    if (raw.length != 16 || _encoded(raw) != seed) throw const Failure('storage');
    final digest = await Sha256().hash(raw);
    raw.fillRange(0, raw.length, 0);
    return RequestKey._(_encoded(digest.bytes.sublist(0, 16)), seed);
  }

  String get forVault => _seed;
  String localCode(String code) => '$code.$_seed';

  Future<Json> seal(String id, int sequence, String request, bool review) =>
      _seal(id, sequence, request, review, now + 30, _aes.newNonce());

  // A deterministic fixture shared with the Rust test. No caller supplying
  // a live request can choose a nonce or extend an expiry.
  @visibleForTesting
  Future<Json> fixture(String id, int sequence, String request, bool review, int deadline, List<int> nonce) =>
      _seal(id, sequence, request, review, deadline, nonce);

  Future<Json> _seal(
    String id,
    int sequence,
    String request,
    bool review,
    int expiresAt,
    List<int> nonce,
  ) async {
    final plain = utf8.encode(request.trim());
    if (plain.isEmpty || plain.length > requestLimit || plain.contains(0)) {
      throw const Failure('request_size');
    }
    final key = SecretKeyData(base64Url.decode(base64Url.normalize(_seed)));
    try {
      final box = await _aes.encrypt(
        [review ? 1 : 0, ...plain],
        secretKey: key,
        nonce: nonce,
        aad: utf8.encode('aixlarity:goal:v1\n$id\n$sequence\n$expiresAt'),
      );
      return {
        'nonce': _encoded(box.nonce),
        'box': _encoded([...box.cipherText, ...box.mac.bytes]),
        'sequence': sequence,
        'expiresAt': expiresAt,
      };
    } finally {
      key.destroy();
      plain.fillRange(0, plain.length, 0);
    }
  }
}
