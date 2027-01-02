import 'dart:convert';
import 'dart:io';
import 'package:aixlarity_mobile/envelope.dart';
import 'package:aixlarity_mobile/main.dart';
import 'package:aixlarity_mobile/model.dart';
import 'package:aixlarity_mobile/relay.dart';
import 'package:aixlarity_mobile/request_draft.dart';
import 'package:aixlarity_mobile/session.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

import 'session_test.dart' show MemoryVault, machine, user, id;
import 'ui_test.dart' show press;

// Test vectors only. Corresponding Rust test lives in mobile/envelope.rs.
const seed = 'AAECAwQFBgcICQoLDA0ODw';
const tag = 'vkXLJgW_Nr695oSEGijw_Q';

class Projects extends MemoryVault implements ProjectVault {
  String? saved;
  @override
  Future<String?> readProjects() async => saved;
  @override
  Future<void> saveProjects(String? value) async {
    saved = value;
  }
}

class TestPhone {
  final vault = Projects()..token = 'test-session';
  final calls = <String>[], boxes = <Json>[];
  bool paid = true, online = true, drop = false;
  int sequence = 3;
  bool planReady = false;
  Json workload = {};
  String? result;
  String projectTag = tag;
  String? receipt;
  String owner = user['id'] as String;
  bool pair = false;
  String deviceId = id;
  TestPhone() {
    vault.saved = jsonEncode({
      'owner': owner,
      'projects': [
        {'key': seed, 'until': now + 1},
      ],
    });
  }
  Session make({String origin = "http://127.0.0.1:61979"}) {
    return Session(
      Relay(
        origin: origin,
        client: MockClient((r) async {
          calls.add(r.url.path);
          expect(r.body.contains(seed), isFalse);
          expect(r.body.contains('補上測試'), isFalse);
          final goal = machine(state: 'finished', running: false, online: online, sequence: sequence)
            ..['id'] = deviceId
            ..['inbox'] = {'tag': projectTag, 'ready': true, 'nonce': receipt, 'result': result};
          (goal['status'] as Json).addAll(workload);
          if (planReady) {
            (goal['inbox'] as Json)['ready'] = false;
            (goal['status'] as Json).addAll({'state': 'draft', 'integrated': 0, 'working': 0, 'waiting': 4});
          }
          final payload = switch (r.url.path) {
            '/v1/config' => {'recovery': true, 'billing': false, 'projectRequests': true},
            '/v1/me' => {
              'account': {...user, 'id': owner, 'pro': paid, 'expiresAt': paid ? now + 300 : null},
              'devices': pair ? [] : [goal],
            },
            '/v1/pair' => {'code': 'ABCDE2X345', 'expiresAt': now + 200},
            '/v1/devices/$id/goals' => receive(r),
            '/v1/logout' => {'ok': true},
            _ => fail('unexpected route'),
          };
          return http.Response.bytes(utf8.encode(jsonEncode(payload)), 200);
        }),
      ),
      vault,
    );
  }

  Json receive(http.Request r) {
    final envelope = jsonDecode(r.body) as Json;
    expect(envelope.keys.toSet(), {'nonce', 'box', 'sequence', 'expiresAt'});
    boxes.add(envelope);
    receipt = envelope['nonce'];
    result = 'pending';
    if (drop) throw const Failure('unavailable');
    return {'ok': true};
  }
}

void main() {
  test('recognizes the same review requests as the desktop', () {
    final cases = File('../crates/aixlarity-core/src/goals/readiness/review.tsv').readAsLinesSync();
    for (final row in cases) {
      final parts = row.split('\t');
      expect(asksForPlan(parts[1]), parts[0] == 'plan', reason: parts[1]);
    }
  });
  test('pairing instructions use the app relay origin and the selected permission only', () {
    String? command(String origin, bool project) {
      final relay = Relay(origin: origin, client: MockClient((_) async => fail('no outbound calls')));
      addTearDown(relay.close);
      return relay.pairingCommand(requests: project);
    }

    const local = 'http://127.0.0.1:61979';
    expect(
      command('https://mobile.aixlarity.com', false),
      'aixlarity goal list\naixlarity mobile FULL_GOAL_ID',
    );
    expect(command('https://mobile.aixlarity.com', true), isNull);
    expect(command('https://example.org:61979', true), isNull);
    expect(command(local, true), 'aixlarity mobile --allow-goals --server "$local"');
    expect(command(local, false), 'aixlarity goal list\naixlarity mobile FULL_GOAL_ID --server "$local"');
    expect(command('https://not;trusted.invalid', true), isNull);
  });
  test('a flag from a remote service cannot authorize project requests', () async {
    final phone = TestPhone();
    final s = phone.make(origin: 'https://mobile.aixlarity.com');
    addTearDown(s.dispose);
    await s.start();
    expect(s.account!.entitled, isTrue);
    expect(s.requestsEnabled, isFalse);
    await expectLater(s.pair(requests: true), throwsA(isA<Failure>()));
    expect(phone.calls, isNot(contains('/v1/pair')));
  });
  test('mobile and Rust agree on the exact Unicode request and authenticated header', () async {
    final key = await RequestKey.restore(seed);
    expect(key.tag, tag);
    final box = await key.fixture(
      '039166e9-a052-4ce0-84fe-450af9fcfa19',
      9,
      '補上測試\n🧪',
      true,
      2000000030,
      List.generate(12, (i) => i + 16),
    );
    expect(box, {
      'nonce': 'EBESExQVFhcYGRob',
      'box': 'xcagM-v3PAmvcbVcYS0boZ0Wb1aOa6l5n4dMK5vOfb_f0A',
      'sequence': 9,
      'expiresAt': 2000000030,
    });
    final a = await key.seal(id, 9, '補上測試', false);
    final b = await key.seal(id, 9, '補上測試', false);
    expect(a['nonce'], isNot(b['nonce']));
    expect((a['nonce'] as String).length, 16);
    expect((a['expiresAt'] as int) - now, inInclusiveRange(28, 30));
    final full = await key.seal(id, 1, '字' * 1365, false);
    expect((full['box'] as String).length, 5483);
    for (final invalid in ['', '   ', '字' * 1366, '\u0000']) {
      await expectLater(key.seal(id, 1, invalid, false), throwsA(isA<Failure>()));
    }
  });

  test(
    'pairing does not post the device secret, restoration stays on one phone and sign-out clears it',
    () async {
      final f = TestPhone()..pair = true;
      final s = f.make();
      await s.start();
      final pair = (await s.pair(requests: true))!;
      expect(pair.code.split('.').first, 'ABCDE2X345');
      final key = await RequestKey.restore(pair.code.split('.').last);
      f.pair = false;
      f.projectTag = key.tag;
      await s.refresh();
      expect(s.hasKey(s.devices.single), isTrue);
      s.dispose();
      final again = f.make();
      addTearDown(again.dispose);
      await again.start();
      expect(again.hasKey(again.devices.single), isTrue);
      await again.end();
      expect(f.vault.saved, isNull);
      expect(f.vault.token, isNull);
    },
  );

  test('another pairing before the first heartbeat keeps the earlier phone key', () async {
    final f = TestPhone()..pair = true;
    final s = f.make();
    addTearDown(s.dispose);
    await s.start();
    final first = (await s.pair(requests: true))!;
    // The other computer just redeemed the previous code, but this phone
    // hasn't seen it in /me yet.
    await s.pair(requests: true);
    f.projectTag = (await RequestKey.restore(first.code.split('.').last)).tag;
    f.pair = false;
    await s.refresh();
    expect(s.hasKey(s.devices.single), isTrue);
    expect((jsonDecode(f.vault.saved!)['projects'] as List).length, greaterThanOrEqualTo(2));
  });

  test('restoring an account elsewhere does not import project permission', () async {
    final f = TestPhone()..owner = 'different-account';
    final s = f.make();
    addTearDown(s.dispose);
    await s.start();
    expect(s.hasKey(s.devices.single), isFalse);
    await expectLater(s.sendGoal(s.devices.single, '補上測試'), throwsA(isA<Failure>()));
    expect(f.boxes, isEmpty);
  });

  test('stale snapshots, offline, downgrade and lost receipts preserve the draft', () async {
    final f = TestPhone();
    final s = f.make();
    addTearDown(s.dispose);
    await s.start();
    final draft = RequestDraft(s);
    addTearDown(draft.dispose);
    draft.editor.text = '補上測試';
    final first = s.devices.single;
    f.sequence++;
    await s.refresh();
    await draft.submit(first);
    expect(draft.message, 'stale');
    f.online = false;
    await s.refresh();
    await draft.submit(s.devices.single);
    expect(f.boxes, isEmpty);
    f.online = true;
    f.drop = true;
    await s.refresh();
    await draft.submit(s.devices.single);
    expect(draft.pending, isTrue);
    await draft.submit(s.devices.single);
    expect(f.boxes, hasLength(1));
    f.result = 'expired';
    await s.refresh();
    expect(draft.pending, isFalse);
    expect(draft.editor.text, '補上測試');
    f.paid = false;
    await s.refresh();
    expect(s.devices.single.inbox, isNull);
    expect(draft.preview, isTrue);
    await expectLater(s.sendGoal(first, '補上測試'), throwsA(isA<Failure>()));
    expect(f.boxes, hasLength(1));
    await s.end();
    expect(draft.editor.text, isEmpty);
  });

  test('duplicate taps, new drafts and switching desktops never reroute a pending request', () async {
    final f = TestPhone();
    final s = f.make();
    addTearDown(s.dispose);
    await s.start();
    final draft = RequestDraft(s);
    addTearDown(draft.dispose);
    final device = draft.selected!;
    draft.editor.text = '補上測試';
    await Future.wait([draft.submit(device), draft.submit(device)]);
    expect(draft.pending, isTrue);
    expect(f.boxes, hasLength(1));
    expect(draft.editor.text, '補上測試');
    draft.editor.text = '下一件工作';
    f.result = 'applied';
    await s.refresh();
    expect(draft.pending, isTrue);
    f.sequence++;
    await s.refresh();
    expect(draft.pending, isFalse);
    expect(draft.message, 'created');
    expect(draft.editor.text, '下一件工作');
    f.deviceId = 'another';
    await s.refresh();
    expect(draft.selected, isNull);
    await draft.submit(s.devices.single);
    expect(f.boxes, hasLength(1));
  });

  for (final zh in [true, false]) {
    testWidgets('project limits use workload even when dispatch is blocked (zh=$zh)', (t) async {
      final phone = TestPhone()
        ..planReady = true
        ..workload = {
          'spentUsd': 0.001,
          'dispatch': {'budget': 1},
        };
      final session = phone.make();
      await t.pumpWidget(Aixlarity(session, initialLocale: Locale(zh ? 'zh' : 'en')));
      await t.pumpAndSettle();
      expect(find.textContaining('<1%'), findsOneWidget);
      await press(t, zh ? '派工預覽' : 'Dispatch preview');
      expect(find.text(zh ? '剩餘工作量不足' : 'Insufficient workload remaining'), findsOneWidget);
      phone.workload = {'spentUsd': 6.0};
      await session.refresh();
      await t.pumpAndSettle();
      expect(find.text(zh ? '工作量已用 100%' : '100% of workload limit used'), findsOneWidget);
      expect(find.textContaining(zh ? '已達工作量上限' : 'Workload limit reached'), findsOneWidget);
      phone.workload = {'budgetUsd': null};
      await session.refresh();
      await t.pumpAndSettle();
      expect(find.textContaining(zh ? '工作量已用' : 'of workload limit used'), findsNothing);
      expect(find.textContaining('USD'), findsNothing);
      await t.pumpWidget(const SizedBox());
    });

    testWidgets('review-only plan is one desktop decision and no mobile approval (zh=$zh)', (t) async {
      final phone = TestPhone()..planReady = true;
      final session = phone.make();
      await t.pumpWidget(Aixlarity(session, initialLocale: Locale(zh ? 'zh' : 'en')));
      await t.pumpAndSettle();
      final count = zh ? '等你處理' : 'Needs you';
      expect(find.bySemanticsLabel('$count 1'), findsOneWidget);
      expect(find.bySemanticsLabel('$count 0'), findsNothing);
      expect(find.text(zh ? '計畫已備妥' : 'Plan ready'), findsOneWidget);
      expect(find.textContaining(zh ? '請在電腦確認計畫' : 'Review the plan on your desktop'), findsOneWidget);
      expect(session.devices.single.available, isFalse);
      expect(find.textContaining('USD'), findsNothing);
      expect(find.text(zh ? '工作量已用 40%' : '40% of workload limit used'), findsOneWidget);
      expect(session.devices.single.goal!.needs, 0); // No pending tool permissions.
      expect(session.devices.single.allows('resume', session.account!), isFalse);
      phone.planReady = false;
      await session.refresh();
      await t.pumpAndSettle();
      expect(find.bySemanticsLabel('$count 0'), findsOneWidget);
      expect(find.text(zh ? '計畫已備妥' : 'Plan ready'), findsNothing);
      await t.pumpWidget(const SizedBox());
    });
  }

  testWidgets('IME candidates ignore shortcuts but the visible word can be sent by touch', (t) async {
    final phone = TestPhone();
    final session = phone.make();
    await t.pumpWidget(Aixlarity(session, initialLocale: const Locale('en')));
    await t.pumpAndSettle();
    final input = find.byKey(const Key('goal-input'));
    await t.tap(input);
    await t.pumpAndSettle();
    t.testTextInput.updateEditingValue(
      const TextEditingValue(
        text: 'Add tests',
        selection: TextSelection.collapsed(offset: 9),
        composing: TextRange(start: 4, end: 9),
      ),
    );
    await t.pumpAndSettle();
    await t.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await t.sendKeyEvent(LogicalKeyboardKey.enter);
    await t.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await t.pumpAndSettle();
    expect(phone.boxes, isEmpty);
    expect(t.widget<TextField>(input).controller!.text, 'Add tests');
    await t.tap(find.byKey(const Key('goal-submit')));
    await t.pumpAndSettle();
    expect(phone.boxes, hasLength(1));
    expect(t.widget<TextField>(input).controller!.text, 'Add tests');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('Pro sends from the composer once, waits for a receipt, then clears that draft', (t) async {
    final f = TestPhone();
    final s = f.make();
    await t.pumpWidget(Aixlarity(s, initialLocale: const Locale('zh')));
    await t.pumpAndSettle();
    final editor = find.byKey(const Key('goal-input'));
    await t.enterText(editor, '先規劃，再補上測試');
    await t.pumpAndSettle();
    await press(t, '規劃');
    expect(f.boxes, hasLength(1));
    expect(t.widget<TextField>(editor).controller!.text, '先規劃，再補上測試');
    expect(find.textContaining('已加密'), findsOneWidget);
    f.result = 'applied';
    f.sequence++;
    await s.refresh();
    await t.pumpAndSettle();
    expect(find.textContaining('電腦已建立目標'), findsOneWidget);
    expect(t.widget<TextField>(editor).controller!.text, isEmpty);
    await t.pumpWidget(const SizedBox());
  });
}
