import 'dart:convert';
import 'package:aixlarity_mobile/main.dart';
import 'package:aixlarity_mobile/model.dart';
import 'package:aixlarity_mobile/relay.dart';
import 'package:aixlarity_mobile/session.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'session_test.dart' show MemoryVault, machine, user;
import 'ui_test.dart' show press;

void main() {
  test('Email OTP sign-in and deletion require two fresh codes', () async {
    final owner = {...user, 'email': 'tester@example.invalid'};
    final vault = MemoryVault();
    final requests = <http.Request>[];
    final relay = Relay(
      client: MockClient((request) async {
        requests.add(request);
        final result = switch (request.url.path) {
          '/v1/config' => {'recovery': false, 'email': true, 'billing': false},
          '/v1/auth/verify' => {'account': owner, 'token': 'short-session'},
          '/v1/me' => {'account': owner, 'devices': []},
          _ => {'ok': true},
        };
        return http.Response(jsonEncode(result), 200);
      }),
    );
    final s = Session(relay, vault);
    addTearDown(s.dispose);
    await s.start();
    await s.config();
    final email = owner['email'] as String;
    await s.sendEmail(email);
    await s.authenticate(email: email, code: '123456');
    expect(vault.token, 'short-session');
    await s.sendEmail(email);
    await s.end(confirm: '654321');
    expect(requests.where((r) => r.url.path == '/v1/auth/start').length, 2);
    expect(jsonDecode(requests.singleWhere((r) => r.url.path == '/v1/auth/verify').body), {
      'email': email,
      'code': '123456',
    });
    expect(jsonDecode(requests.last.body), {'code': '654321'});
    expect(vault.token, isNull);
  });

  test(
    'Existing recovery accounts can sign in and revoke a session even with registration paused',
    () async {
      final vault = MemoryVault();
      final requests = <http.Request>[];
      final s = Session(
        Relay(
          client: MockClient((r) async {
            requests.add(r);
            final data = switch (r.url.path) {
              '/v1/config' => {'email': false, 'recovery': false, 'billing': false},
              '/v1/auth/recover' => {'account': user, 'token': 'returned-session'},
              '/v1/me' => {'account': user, 'devices': []},
              _ => {'ok': true},
            };
            return http.Response(jsonEncode(data), 200);
          }),
        ),
        vault,
      );
      addTearDown(s.dispose);
      await s.start();
      await s.config();
      await expectLater(s.register(), throwsA(isA<Failure>()));
      await s.authenticate(code: 'test-only');
      expect(vault.token, 'returned-session');
      await s.end();
      expect(requests.last.url.path, '/v1/logout');
      expect(requests.last.headers['Authorization'], 'Bearer returned-session');
      expect(vault.token, isNull);
    },
  );

  testWidgets('Pairing retains full account until the desktop confirms and sends a heartbeat', (t) async {
    final vault = MemoryVault()..token = 'stored';
    final devices = <Json>[];
    final s = Session(
      Relay(
        client: MockClient((r) async {
          final data = switch (r.url.path) {
            '/v1/config' => {'email': false, 'recovery': true, 'billing': false},
            '/v1/pair' => {'code': 'ABCDEFGHIJ', 'expiresAt': now + 90},
            '/v1/me' => {'account': user, 'devices': devices},
            _ => {'ok': true},
          };
          return http.Response.bytes(utf8.encode(jsonEncode(data)), 200);
        }),
      ),
      vault,
    );
    await t.pumpWidget(Aixlarity(s, initialLocale: const Locale('en')));
    await t.pumpAndSettle();
    await press(t, 'Link a desktop');
    await press(t, 'Link desktop');
    expect(find.textContaining('--allow-resume'), findsNothing);
    devices.add({...machine(online: false), 'status': null});
    await s.refresh();
    await t.pump(const Duration(seconds: 2));
    expect(find.text('#${user['id']}'), findsOneWidget);
    expect(find.text('ABCDEFGHIJ'), findsNothing);
    devices[0] = machine();
    await s.refresh();
    await t.pump(const Duration(seconds: 2));
    await t.pumpAndSettle();
    expect(find.text('#${user['id']}'), findsNothing);
    expect(find.text('Linked desktops'), findsOneWidget);
    expect(find.textContaining('Pro'), findsNothing);
    await press(t, 'Account');
    expect(find.text('Free plan'), findsOneWidget);
    expect(find.text('Aixlarity Pro'), findsNothing);
    await t.pumpWidget(const SizedBox());
  });
}
