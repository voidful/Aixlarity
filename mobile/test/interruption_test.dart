import 'dart:async';
import 'dart:convert';

import 'package:aixlarity_mobile/main.dart';
import 'package:aixlarity_mobile/model.dart';
import 'package:aixlarity_mobile/relay.dart';
import 'package:aixlarity_mobile/request_draft.dart';
import 'package:aixlarity_mobile/session.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

import 'request_test.dart' show Projects, TestPhone, seed, tag;
import 'session_test.dart' show MemoryVault, machine, user;
import 'ui_test.dart' show press;

class _LostResponse extends TestPhone {
  @override
  Json receive(http.Request r) {
    super.receive(r);
    // The relay stored the request. The desktop responded before /me.
    result = 'denied';
    throw const Failure('unavailable');
  }
}

class _PhoneVault extends Projects {
  bool locked = false;

  @override
  Future<String?> readProjects() async {
    if (locked) throw const Failure('storage');
    return super.readProjects();
  }
}

void main() {
  for (final locked in [false, true]) {
    test('a temporarily hidden project or locked vault keeps the original link (locked=$locked)', () async {
      final saved = jsonEncode({
        'owner': user['id'],
        'projects': [
          {'key': seed, 'until': now - 10},
        ],
      });
      final vault = _PhoneVault()
        ..token = 'session'
        ..saved = saved
        ..locked = locked;
      var enabled = locked;
      final paths = <String>[];
      final session = Session(
        Relay(
          origin: 'http://127.0.0.1:61979',
          client: MockClient((r) async {
            paths.add(r.url.path);
            final result = switch (r.url.path) {
              '/v1/config' => {'projectRequests': enabled},
              '/v1/me' => {
                'account': {...user, 'pro': true, 'expiresAt': now + 300},
                'devices': [
                  {
                    ...machine(),
                    if (enabled) 'inbox': {'tag': tag, 'ready': false},
                  },
                ],
              },
              '/v1/pair' => {'code': 'ABCDE2X345', 'expiresAt': now + 200},
              _ => fail('unexpected route'),
            };
            return http.Response.bytes(utf8.encode(jsonEncode(result)), 200);
          }),
        ),
        vault,
      );
      addTearDown(session.dispose);
      await session.start();
      if (locked) {
        expect(session.error, 'storage');
        await expectLater(
          session.pair(requests: true),
          throwsA(isA<Failure>().having((e) => e.code, 'code', 'storage')),
        );
        expect(paths, isNot(contains('/v1/pair')));
      }
      expect(vault.saved, saved);
      vault.locked = false;
      enabled = true;
      await session.config();
      await session.refresh();
      expect(session.hasKey(session.devices.single), isTrue);
    });
  }

  test('a desktop rejection is more useful than a lost POST response', () async {
    final phone = _LostResponse();
    final session = phone.make();
    addTearDown(session.dispose);
    await session.start();
    final draft = RequestDraft(session);
    addTearDown(draft.dispose);
    draft.editor.text = '補上測試';
    await draft.submit(draft.selected!);
    expect(draft.pending, isFalse);
    expect(draft.message, 'denied');
    expect(draft.editor.text, '補上測試');
    expect(phone.boxes, hasLength(1));
  });

  for (final edit in [false, true]) {
    testWidgets('resume reconciles a late receipt without resending or clearing another draft (edit=$edit)', (
      t,
    ) async {
      final phone = TestPhone()..drop = true;
      final session = phone.make();
      await t.pumpWidget(Aixlarity(session, initialLocale: const Locale('en')));
      await t.pumpAndSettle();
      final input = find.byKey(const Key('goal-input'));
      await t.enterText(input, 'Add tests');
      await press(t, 'Send');
      session.active(false);
      await t.pump(const Duration(seconds: 40));
      expect(find.textContaining('No receipt yet'), findsOneWidget);
      if (edit) await t.enterText(input, 'Next draft');
      phone.result = 'applied';
      session.active(true);
      await t.pumpAndSettle();
      expect(find.textContaining('Goal created'), findsNothing);
      phone.sequence++;
      await session.refresh();
      await t.pumpAndSettle();
      expect(find.textContaining('Goal created'), findsOneWidget);
      expect(t.widget<TextField>(input).controller!.text, edit ? 'Next draft' : '');
      expect(phone.boxes, hasLength(1));
      await t.pumpWidget(const SizedBox());
    });
  }

  testWidgets('a draft typed during token recovery cannot follow the user into another account', (t) async {
    final pending = Completer<http.Response>();
    final vault = MemoryVault()..token = 'expired';
    final session = Session(
      Relay(
        client: MockClient((r) async {
          if (r.url.path == '/v1/config') return http.Response('{}', 200);
          if (r.headers['Authorization'] == 'Bearer expired') return pending.future;
          return http.Response(jsonEncode({'account': user, 'devices': []}), 200);
        }),
      ),
      vault,
    );
    await t.pumpWidget(Aixlarity(session, initialLocale: const Locale('en')));
    await t.pump();
    expect(session.signedIn, isTrue);
    expect(session.account, isNull);
    final input = find.byKey(const Key('goal-input'));
    await t.enterText(input, 'Private draft');
    pending.complete(http.Response('{"error":"unauthorized"}', 401));
    await t.pumpAndSettle();
    expect(session.signedIn, isFalse);
    await session.signIn({'account': user, 'token': 'new'});
    await t.pumpAndSettle();
    expect(t.widget<TextField>(input).controller!.text, isEmpty);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('an expired session closes the active preview and removes its contents', (t) async {
    final vault = MemoryVault()..token = 'test';
    var expired = false;
    final session = Session(
      Relay(
        client: MockClient((r) async {
          if (r.url.path == '/v1/config') return http.Response('{}', 200);
          if (expired) return http.Response('{"error":"unauthorized"}', 401);
          return http.Response(jsonEncode({'account': user, 'devices': []}), 200);
        }),
      ),
      vault,
    );
    await t.pumpWidget(Aixlarity(session, initialLocale: const Locale('en')));
    await t.pumpAndSettle();
    await t.enterText(find.byKey(const Key('goal-input')), 'Private draft');
    await press(t, 'Preview');
    expect(find.text('Request preview'), findsOneWidget);
    expired = true;
    await session.refresh();
    await t.pumpAndSettle();
    expect(find.text('Private draft'), findsNothing);
    expect(find.text('Request preview'), findsNothing);
    expect(find.textContaining('Your session expired'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });

  test('logout excludes simultaneous polling, pairing and a second logout', () async {
    final vault = MemoryVault()..token = 'session';
    final logout = Completer<http.Response>();
    final paths = <String>[];
    final session = Session(
      Relay(
        client: MockClient((r) async {
          paths.add(r.url.path);
          if (r.url.path == '/v1/logout') return logout.future;
          if (r.url.path == '/v1/config') return http.Response('{}', 200);
          return http.Response(jsonEncode({'account': user, 'devices': []}), 200);
        }),
      ),
      vault,
    );
    addTearDown(session.dispose);
    await session.start();
    final closing = session.end();
    expect(session.busy, isTrue);
    await session.refresh();
    await expectLater(session.pair(), throwsA(isA<Failure>()));
    await expectLater(session.end(), throwsA(isA<Failure>()));
    logout.complete(http.Response('{"ok":true}', 200));
    await closing;
    expect(paths, ['/v1/me', '/v1/config', '/v1/logout']);
    expect(session.signedIn, isFalse);
    expect(session.busy, isFalse);
    expect(vault.token, isNull);
  });

  test('a revoked poll cannot reopen sign-in before logout completes', () async {
    final vault = MemoryVault()..token = 'session';
    final poll = Completer<http.Response>(), logout = Completer<http.Response>();
    var waiting = false;
    final session = Session(
      Relay(
        client: MockClient((r) async {
          if (r.url.path == '/v1/logout') return logout.future;
          if (r.url.path == '/v1/config') return http.Response('{}', 200);
          if (waiting) return poll.future;
          return http.Response(jsonEncode({'account': user, 'devices': []}), 200);
        }),
      ),
      vault,
    );
    addTearDown(session.dispose);
    await session.start();
    waiting = true;
    final refreshing = session.refresh();
    final closing = session.end();
    poll.complete(http.Response('{"error":"unauthorized"}', 401));
    await refreshing;
    expect(session.signedIn, isTrue);
    logout.complete(http.Response('{"ok":true}', 200));
    await closing;
    expect(session.signedIn, isFalse);
  });

  test('a failed deletion keeps the account usable', () async {
    final vault = MemoryVault()..token = 'session';
    final session = Session(
      Relay(
        client: MockClient((r) async {
          if (r.url.path == '/v1/account') return http.Response('{"error":"invalid_code"}', 400);
          if (r.url.path == '/v1/config') return http.Response('{}', 200);
          return http.Response.bytes(
            utf8.encode(
              jsonEncode({
                'account': user,
                'devices': [machine()],
              }),
            ),
            200,
          );
        }),
      ),
      vault,
    );
    addTearDown(session.dispose);
    await session.start();
    await expectLater(session.end(confirm: 'bad-code'), throwsA(isA<Failure>()));
    expect(session.busy, isFalse);
    expect(vault.token, 'session');
    await session.refresh();
    expect(session.devices, hasLength(1));
    expect(session.fresh, isTrue);
  });

  for (final zh in [true, false]) {
    testWidgets('sign-out warns about the key and explains how to pair again (zh=$zh)', (t) async {
      final phone = TestPhone();
      final session = phone.make();
      await t.pumpWidget(Aixlarity(session, initialLocale: Locale(zh ? 'zh' : 'en')));
      await t.pumpAndSettle();
      await press(t, zh ? '帳號' : 'Account');
      final logout = zh ? '登出' : 'Sign out';
      await press(t, logout);
      expect(find.textContaining(zh ? '交辦金鑰' : 'project keys'), findsOneWidget);
      await press(t, zh ? '取消' : 'Cancel');
      expect(session.hasKey(session.devices.single), isTrue);
      await press(t, logout);
      await press(t, logout, last: true);
      expect(phone.vault.saved, isNull);
      await session.signIn({'account': user, 'token': 'new'});
      await t.pumpAndSettle();
      await press(t, zh ? '裝置' : 'Devices');
      expect(find.textContaining(zh ? '重新配對' : 'Pair again'), findsOneWidget);
      expect(session.hasKey(session.devices.single), isFalse);
      expect(phone.boxes, isEmpty);
      await t.pumpWidget(const SizedBox());
    });

    testWidgets('project pairing stops displaying its code after Pro expires (zh=$zh)', (t) async {
      final phone = TestPhone()..pair = true;
      final session = phone.make();
      await t.pumpWidget(Aixlarity(session, initialLocale: Locale(zh ? 'zh' : 'en')));
      await t.pumpAndSettle();
      await press(t, zh ? '裝置' : 'Devices');
      await press(t, zh ? '連結電腦' : 'Link desktop');
      await press(t, zh ? '允許交辦' : 'Allow requests');
      final copy = zh ? '複製完整配對碼' : 'Copy complete code';
      await t.ensureVisible(find.text(copy));
      await t.pumpAndSettle();
      expect(find.textContaining('ABCDE2X345.'), findsOneWidget);
      phone.paid = false;
      await session.refresh();
      await t.pump(const Duration(seconds: 2));
      await t.pumpAndSettle();
      expect(find.text(copy), findsNothing);
      expect(find.textContaining('ABCDE2X345.'), findsNothing);
      expect(find.textContaining(zh ? '需要有效的 Pro' : 'An active Pro'), findsOneWidget);
      expect(phone.calls.where((path) => path == '/v1/pair'), hasLength(2));
      await t.pumpWidget(const SizedBox());
    });
  }
}
