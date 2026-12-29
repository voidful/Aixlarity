import 'dart:convert';
import 'package:aixlarity_mobile/model.dart';
import 'package:aixlarity_mobile/relay.dart';
import 'package:aixlarity_mobile/session.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

class MemoryVault implements Vault {
  String? token;
  @override
  Future<String?> load() async => token;
  @override
  Future<void> save(String? value) async => token = value;
}

const user = {'id': 'aabbccdd-0000-4111-9111-111111111111', 'email': null, 'pro': false, 'expiresAt': null};
const id = '00000000-0000-4000-9000-000000000000';
const account = Account('test', null, false, null);
final pro = Account('test', null, true, now + 3600);
Json machine({
  String state = 'running',
  bool running = true,
  bool online = true,
  bool allow = true,
  bool pending = false,
  int limit = 5,
  int workers = 2,
  int sequence = 3,
}) => {
  'id': id,
  'label': '桌上型電腦',
  'online': online,
  'lastSeen': now,
  'allowResume': allow,
  'command': pending ? {'action': 'pause', 'result': 'pending'} : null,
  'status': <String, dynamic>{
    'sequence': sequence,
    'state': state,
    'running': running,
    'working': 1,
    'waiting': 2,
    'blocked': 0,
    'needs': 0,
    'total': 4,
    'integrated': 1,
    'workers': workers,
    'spentUsd': 2.0,
    'budgetUsd': limit,
  },
};

void main() {
  test('Cleartext, embedded credentials and path traversal are rejected', () {
    for (final uri in ['http://aixlarity.com', 'https://test@example.invalid', 'https://a.invalid?key=x']) {
      expect(() => Relay(origin: uri), throwsA(isA<Failure>()));
    }
    expect(() => Relay.deviceRoute('../account'), throwsA(isA<Failure>()));
  });

  test('Long-running work and local permissions bound all controls', () {
    for (final state in ['running', 'finishing', 'needs_you']) {
      final d = Device.parse(machine(state: state));
      expect(d.allows('pause', account), false);
      expect(d.allows('pause', Account('test', null, true, now - 1)), false);
      expect(d.allows('pause', pro), true);
      expect(d.allows('drain', account), false);
      expect(d.allows('drain', pro), state == 'running');
      expect(d.allows('resume', pro), false);
    }
    final paused = Device.parse(machine(state: 'paused', running: false));
    expect(paused.allows('resume', pro), true);
    expect(paused.allows('resume', Account('test', null, true, now - 1)), false);
    for (final data in [
      machine(online: false),
      machine(pending: true),
      machine(state: 'paused', running: false, allow: false),
      machine(state: 'paused', running: false, limit: 2),
      machine(state: 'paused', running: false, workers: 0),
      for (final state in ['draft', 'planning', 'stopping', 'interrupted', 'stopped', 'finished', 'accepted'])
        machine(state: state),
    ]) {
      for (final action in ['pause', 'resume', 'drain', 'approve']) {
        expect(Device.parse(data).allows(action, pro), false);
      }
    }
  });

  test('Recovery is transient, foreground refresh cannot rebase a stale command', () async {
    final vault = MemoryVault();
    final requests = <http.Request>[];
    int seq = 3;
    final client = MockClient((request) async {
      requests.add(request);
      final data = switch (request.url.path) {
        '/v1/config' => {'email': false, 'billing': false, 'recovery': true},
        '/v1/auth/register' => {'account': user, 'token': 'session', 'recovery': 'one-time'},
        '/v1/me' => {
          'account': {...user, 'pro': true, 'expiresAt': now + 3600},
          'devices': [machine(sequence: seq)],
        },
        _ => {'ok': true},
      };
      return http.Response.bytes(utf8.encode(jsonEncode(data)), 200);
    });
    final session = Session(Relay(client: client), vault);
    addTearDown(session.dispose);
    await session.start();
    expect(requests, isEmpty);
    await session.config();
    await expectLater(session.sendEmail('demo@example.invalid'), throwsA(isA<Failure>()));
    final signup = await session.register();
    expect(vault.token, isNull);
    await session.signIn(signup);
    expect(vault.token, 'session');
    expect(session.account!.email, isNull);
    expect(session.billing, isNull);
    final old = session.devices.single;
    expect(old.label, '桌上型電腦');
    session.active(false);
    final before = requests.length;
    await session.refresh();
    expect(requests.length, before);
    seq = 4;
    session.active(true);
    await Future<void>.delayed(Duration.zero);
    await expectLater(session.act(old, 'pause'), throwsA(isA<Failure>()));
    expect(requests.where((r) => r.url.path.endsWith('/command')), isEmpty);
    await session.act(session.devices.single, 'pause');
    final act = requests.singleWhere((r) => r.url.path.endsWith('/command'));
    expect(act.headers['Authorization'], 'Bearer session');
    expect(jsonDecode(act.body), {'action': 'pause', 'sequence': 4});
    expect(act.followRedirects, isFalse);
    await session.end(confirm: 'one-time');
    expect(requests.last.method, 'DELETE');
    expect(jsonDecode(requests.last.body), {'recovery': 'one-time'});
    expect(vault.token, isNull);
    expect(session.signedIn, isFalse);
  });

  test('Unauthorized reload clears the token and never exposes the stored identity', () async {
    final vault = MemoryVault()..token = 'invalid';
    final session = Session(
      Relay(client: MockClient((r) async => http.Response('{"error":"unauthorized"}', 401))),
      vault,
    );
    addTearDown(session.dispose);
    await session.start();
    expect(vault.token, isNull);
    expect(session.signedIn, false);
    expect(session.devices, isEmpty);
    expect(session.error, 'unauthorized');
  });
}
