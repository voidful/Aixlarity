import 'dart:convert';
import 'dart:ui' as ui;
import 'package:aixlarity_mobile/dashboard.dart';
import 'package:aixlarity_mobile/demo.dart';
import 'package:aixlarity_mobile/main.dart';
import 'package:aixlarity_mobile/model.dart';
import 'package:aixlarity_mobile/relay.dart';
import 'package:aixlarity_mobile/session.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart' show RenderParagraph;
import 'package:flutter_test/flutter_test.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';

import 'session_test.dart' show MemoryVault, account, machine, user;
import 'ui_test.dart' show press;

const labels = {
  'ready': ('下一批可派工', 'Ready for the next batch'),
  'prerequisite': ('等前置工單整合', 'Waiting for prerequisites'),
  'check_dependency': ('等其他工單完成才能驗收', 'Checks need another ticket’s work'),
  'held': ('已暫緩', 'On hold'),
  'draining': ('收尾中，暫不派新工單', 'Finishing current work'),
  'planning': ('等候新計畫', 'Waiting for the new plan'),
  'workers': ('代理名額已滿', 'No free agents'),
  'provider_capacity': ('服務名額已滿', 'Service at capacity'),
  'cooldown': ('服務暫時限制用量', 'Service rate limit'),
  'quota': ('服務額度不足', 'Low service quota'),
  'budget': ('目標剩餘預算不足', 'Low goal budget'),
  'overlap': ('檔案範圍重疊', 'Overlapping files'),
};

void main() {
  testWidgets(
    'Dispatch header has its own hit target and each reason is read separately',
    (t) async {
      t.view.devicePixelRatio = 1;
      t.view.physicalSize = const Size(390, 1000);
      addTearDown(t.view.resetPhysicalSize);
      addTearDown(t.view.resetDevicePixelRatio);
      final s = Session(Relay(client: MockClient((_) async => fail('Offline only'))), MemoryVault())
        ..exercise();
      addTearDown(s.dispose);
      await t.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: Center(child: GoalCard(s.devices.first, session: s)),
          ),
        ),
      );
      await t.pumpAndSettle();
      const title = 'Dispatch preview';
      final header = find.bySemanticsLabel(title);
      final closed = t.getSemantics(header);
      expect(closed.label, title);
      expect(closed.value, '1 ready · 2 waiting');
      expect(closed.flagsCollection.isButton, isTrue);
      expect(closed.flagsCollection.isExpanded, ui.Tristate.isFalse);
      expect(closed.getSemanticsData().hasAction(ui.SemanticsAction.tap), isTrue);
      final bounds = t.getRect(header);
      expect(bounds.height, inInclusiveRange(44, 100));
      expect(bounds.contains(t.getCenter(find.text(title))), isTrue);
      // XCUITest taps the center of the accessible element, not the text.
      await t.tapAt(bounds.center);
      await t.pumpAndSettle();
      final open = t.getSemantics(header);
      expect(open.flagsCollection.isExpanded, ui.Tristate.isTrue);
      expect(t.getRect(header).height, bounds.height);
      final ids = {open.id};
      for (final reason in ['Ready for the next batch', 'Waiting for prerequisites', 'Overlapping files']) {
        final row = t.getSemantics(find.bySemanticsLabel('$reason, 1 ticket'));
        expect(ids.add(row.id), isTrue);
        expect(row.getSemanticsData().hasAction(ui.SemanticsAction.tap), isFalse);
        expect(row.rect.height, lessThan(bounds.height));
      }
      t.semantics.tap(find.semantics.byLabel(title));
      await t.pumpAndSettle();
      expect(find.bySemanticsLabel('Overlapping files, 1 ticket'), findsNothing);
      expect(t.getSemantics(header).flagsCollection.isExpanded, ui.Tristate.isFalse);
    },
    variant: const TargetPlatformVariant({TargetPlatform.iOS, TargetPlatform.android}),
  );

  test('Only known counts on unfinished tickets reach the preview', () {
    expect(Device.parse(machine()).goal!.dispatch, isEmpty);
    for (final malformed in [
      null,
      {},
      ['ready'],
      {'ready': 0},
      {'overlap': -1},
      {'budget': 1.5},
      {'ready': '1'},
      {'ready': 4},
      {'ready': 2, 'quota': 2},
      {'quota': 1, 'private name': 1},
    ]) {
      final data = machine();
      data['status']['dispatch'] = malformed;
      final device = Device.parse(data);
      expect(device.goal!.dispatch, isEmpty);
      expect(device.allows('pause', account), isFalse);
      expect(device.allows('drain', account), isFalse);
    }
    expect(DispatchReason.parse({'held': 0, 'ready': 1, 'prerequisite': 2}, 3), {
      DispatchReason.ready: 1,
      DispatchReason.prerequisite: 2,
    });
  });

  test('Demo counts change with free slots and reset locally', () {
    final demo = Demo();
    for (final (action, ready) in [('pause', 4), ('resume', 0), ('drain', 2)]) {
      demo.command(demo.devices.first, action);
      final goal = demo.devices.first.goal!;
      expect(goal.dispatch[DispatchReason.ready] ?? 0, ready);
      expect(goal.dispatch.values.fold(0, (sum, n) => sum + n), goal.waiting);
    }
    expect(Demo().devices.first.goal!.dispatch[DispatchReason.ready], 1);
  });

  for (final language in ['zh', 'en']) {
    testWidgets('$language status labels and counts stay together at 320 dp and 200% text', (t) async {
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.resetPhysicalSize);
      addTearDown(t.view.resetDevicePixelRatio);
      addTearDown(t.platformDispatcher.clearTextScaleFactorTestValue);
      final names = language == 'zh'
          ? ['進行中', '等候中', '受阻', '等你處理']
          : ['Working', 'Waiting', 'Blocked', 'Needs you'];
      for (final (width, scale, waiting) in [(720.0, 1.0, 2), (320.0, 2.0, 2), (320.0, 1.6, 999998)]) {
        t.view.physicalSize = Size(width, 1200);
        t.platformDispatcher.textScaleFactorTestValue = scale;
        final data = machine();
        (data['status'] as Json).addAll({'waiting': waiting, 'total': waiting + 2});
        await t.pumpWidget(
          MaterialApp(
            locale: Locale(language),
            supportedLocales: const [Locale('zh'), Locale('en')],
            localizationsDelegates: GlobalMaterialLocalizations.delegates,
            home: Scaffold(
              body: SingleChildScrollView(
                padding: const EdgeInsets.all(16),
                child: GoalCard(Device.parse(data)),
              ),
            ),
          ),
        );
        await t.pumpAndSettle();
        // A RenderFlex overflow check misses words split across several lines.
        for (final text in [...names, '$waiting']) {
          final box = t.renderObject<RenderParagraph>(find.text(text));
          expect(
            box.size.width + 0.1,
            greaterThanOrEqualTo(box.getMaxIntrinsicWidth(double.infinity)),
            reason: '$text at $width dp and $scale text',
          );
        }
        final rows = names.map((label) => t.getTopLeft(find.text(label)).dy).toSet();
        expect(rows.length, width > 600 ? 1 : greaterThan(1));
        expect(find.bySemanticsLabel('${names[1]} $waiting'), findsOneWidget);
      }
    });

    testWidgets('$language free progress stays available when details and controls expire', (t) async {
      final zh = language == 'zh';
      final device = machine();
      device['status']['needs'] = 7;
      device['status']['dispatch'] = {'held': 1};
      Json member = {...user, 'pro': true, 'expiresAt': now + 600};
      final devices = [
        device,
        {...machine(), 'label': 'Extra', 'id': 'other'},
      ];
      final s = Session(
        Relay(
          client: MockClient((r) async {
            expect(r.method, 'GET');
            final data = switch (r.url.path) {
              '/v1/config' => {'recovery': true, 'email': false, 'billing': false},
              '/v1/me' => {'account': member, 'devices': devices},
              _ => fail('No remote command or purchase should be sent'),
            };
            return http.Response.bytes(utf8.encode(jsonEncode(data)), 200);
          }),
        ),
        MemoryVault()..token = 'mock-session',
      );
      await t.pumpWidget(Aixlarity(s, initialLocale: Locale(language)));
      await t.pumpAndSettle();
      final old = s.devices.first;
      final toggle = zh ? '派工預覽' : 'Dispatch preview';
      final pause = zh ? '暫停' : 'Pause';
      expect(find.text(toggle), findsOneWidget);
      expect(find.text('USD 2.00 / 5.00'), findsNWidgets(devices.length));
      member = {...member, 'expiresAt': now - 1};
      await s.refresh();
      await t.pumpAndSettle();
      await expectLater(s.act(old, 'pause'), throwsA(isA<Failure>()));
      void summaryOnly() {
        expect(find.text('25%'), findsOneWidget);
        expect(find.text(zh ? '已整合 1 / 4 張工單' : '1 / 4 tickets integrated'), findsOneWidget);
        for (final text in [toggle, pause, 'Extra', zh ? '做完手邊工作再停' : 'Finish current work']) {
          expect(find.text(text), findsNothing);
        }
        expect(find.textContaining('USD'), findsNothing);
        expect(find.textContaining(zh ? '7 項要求' : '7 requests'), findsNothing);
        expect(s.devices.first.goal, isNull);
      }

      summaryOnly();
      member = {...user};
      device['progress'] = {'integrated': 1, 'total': 4};
      device['status'] = null;
      await s.refresh();
      await t.pumpAndSettle();
      summaryOnly();
      await press(t, zh ? '裝置' : 'Devices');
      expect(find.text('Extra'), findsOneWidget);
      expect(find.text(zh ? '解除連結' : 'Unlink'), findsNWidgets(2));
      expect(t.takeException(), isNull);
      await t.pumpWidget(const SizedBox());
    });

    testWidgets('$language preview on Pro, narrow screen and large text', (t) async {
      final zh = language == 'zh';
      t.view.devicePixelRatio = 1;
      t.view.physicalSize = const Size(320, 660);
      t.platformDispatcher.textScaleFactorTestValue = 1.7;
      t.platformDispatcher.platformBrightnessTestValue = zh ? Brightness.dark : Brightness.light;
      addTearDown(t.platformDispatcher.clearTextScaleFactorTestValue);
      addTearDown(t.platformDispatcher.clearPlatformBrightnessTestValue);
      addTearDown(t.view.resetPhysicalSize);
      addTearDown(t.view.resetDevicePixelRatio);

      final device = machine();
      final status = device['status'] as Json;
      status.addAll({
        'total': 15,
        'waiting': 13,
        'dispatch': {for (final key in labels.keys) key: key == 'ready' ? 2 : 1},
      });
      final s = Session(
        Relay(
          client: MockClient((r) async {
            expect(r.method, 'GET');
            final data = switch (r.url.path) {
              '/v1/config' => {'recovery': true, 'email': false, 'billing': false},
              '/v1/me' => {
                'account': {...user, 'pro': true, 'expiresAt': now + 600},
                'devices': [device],
              },
              _ => fail('No command should be sent'),
            };
            return http.Response.bytes(utf8.encode(jsonEncode(data)), 200);
          }),
        ),
        MemoryVault()..token = 'mock-session',
      );
      await t.pumpWidget(Aixlarity(s, initialLocale: Locale(language)));
      await t.pumpAndSettle();
      final title = zh ? '派工預覽' : 'Dispatch preview';
      expect(find.text(zh ? '可派工 2 張 · 等候 11 張' : '2 ready · 11 waiting'), findsOneWidget);
      expect(find.text(zh ? '服務額度不足' : 'Low service quota'), findsNothing);
      await press(t, title);
      for (final value in labels.values) {
        expect(find.text(zh ? value.$1 : value.$2), findsOneWidget);
      }
      expect(
        find.bySemanticsLabel(zh ? '下一批可派工，2 張工單' : 'Ready for the next batch, 2 tickets'),
        findsOneWidget,
      );
      expect(find.textContaining(zh ? '實際派工時間由電腦決定' : 'desktop decides when work starts'), findsOneWidget);
      expect(find.text(zh ? '暫停' : 'Pause'), findsOneWidget);
      expect(find.text(zh ? '做完手邊工作再停' : 'Finish current work'), findsOneWidget);

      // Polling should update the counts in place, not collapse the preview.
      status['dispatch'] = {'quota': 3};
      await s.refresh();
      await t.pumpAndSettle();
      expect(find.text(zh ? '服務額度不足' : 'Low service quota'), findsOneWidget);
      expect(find.text(zh ? '檔案範圍重疊' : 'Overlapping files'), findsNothing);
      expect(find.text(zh ? '可派工 0 張 · 等候 3 張' : '0 ready · 3 waiting'), findsOneWidget);
      status.remove('dispatch');
      await s.refresh();
      await t.pumpAndSettle();
      expect(find.text(title), findsNothing);
      expect(find.text(zh ? '暫停' : 'Pause'), findsOneWidget);
      expect(t.takeException(), isNull);
      await t.pumpWidget(const SizedBox());
    });
  }
}
