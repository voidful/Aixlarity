import 'dart:convert';
import 'package:aixlarity_mobile/main.dart';
import 'package:aixlarity_mobile/model.dart' show DispatchReason;
import 'package:aixlarity_mobile/relay.dart';
import 'package:aixlarity_mobile/session.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'session_test.dart' show MemoryVault, user;

Future<void> press(WidgetTester t, String title, {bool last = false}) async {
  final target = last ? find.text(title).last : find.text(title).first;
  if (find.text(title).evaluate().isEmpty) {
    await t.scrollUntilVisible(
      find.text(title),
      95,
      scrollable: find.byType(Scrollable).first,
      maxScrolls: 12,
    );
  }
  await t.ensureVisible(target);
  await t.pumpAndSettle();
  await t.tap(target);
  await t.pumpAndSettle();
  expect(t.takeException(), isNull);
}

void main() {
  for (final recovery in [true, false]) {
    testWidgets('zh-TW distinguishes ${recovery ? "recovery" : "email"} errors and next steps', (t) async {
      final paths = <String>[];
      final vault = MemoryVault();
      final s = Session(
        Relay(
          client: MockClient((request) async {
            paths.add(request.url.path);
            if (request.url.path == '/v1/config') {
              return http.Response(jsonEncode({'recovery': true, 'email': true, 'billing': false}), 200);
            }
            if (request.url.path == '/v1/auth/start') return http.Response('{"ok":true}', 200);
            return http.Response('{"error":"invalid_code"}', 400);
          }),
        ),
        vault,
      );
      await t.pumpWidget(Aixlarity(s, initialLocale: const Locale('zh', 'TW')));
      await t.pumpAndSettle();
      await press(t, '免費註冊或登入');
      await press(t, recovery ? '已有復原碼？登入' : '以電子郵件登入或註冊');
      if (!recovery) {
        await t.enterText(find.byType(TextField), 'user@example.invalid');
        await press(t, '寄送驗證碼');
      }
      await t.enterText(find.byType(TextField), recovery ? 'not-a-recovery-code' : '123456');
      await press(t, '登入');
      expect(paths.last, recovery ? '/v1/auth/recover' : '/v1/auth/verify');
      expect(vault.token, isNull);
      expect(find.textContaining('復原碼無法補發'), recovery ? findsOneWidget : findsNothing);
      expect(find.textContaining('驗證碼無效'), recovery ? findsNothing : findsOneWidget);
      const again = '返回信箱設定，重新申請驗證碼';
      expect(find.text(again), recovery ? findsNothing : findsOneWidget);
      expect(
        find.descendant(of: find.byType(TextButton), matching: find.textContaining('信箱')),
        recovery ? findsNothing : findsOneWidget,
      );
      if (!recovery) {
        await press(t, again);
        expect(find.text('寄送驗證碼'), findsOneWidget);
        expect(paths.where((path) => path == '/v1/auth/start'), hasLength(1));
      }
    });
  }

  for (final lang in ['zh', 'en']) {
    testWidgets('$lang explains the same free plan before registration and on the welcome screen', (t) async {
      t.view.devicePixelRatio = 1;
      t.view.physicalSize = const Size(320, 680);
      t.platformDispatcher.textScaleFactorTestValue = 1.4;
      addTearDown(t.view.resetPhysicalSize);
      addTearDown(t.view.resetDevicePixelRatio);
      addTearDown(t.platformDispatcher.clearTextScaleFactorTestValue);
      final zh = lang == 'zh';
      final paths = <String>[];
      final s = Session(
        Relay(
          client: MockClient((r) async {
            paths.add(r.url.path);
            return http.Response('{"recovery":true,"email":false,"billing":false}', 200);
          }),
        ),
        MemoryVault(),
      );
      await t.pumpWidget(Aixlarity(s, initialLocale: Locale(lang)));
      await t.pumpAndSettle();
      final summary = zh
          ? '免費連結一台電腦，查看連線狀態和整合進度。詳細狀態與遠端操作需訂閱 Pro。'
          : 'Check connectivity and progress on one desktop for free. Details and remote controls require Pro.';
      expect(find.text(summary), findsOneWidget);
      await press(t, zh ? '免費註冊或登入' : 'Sign up free or sign in');
      expect(find.text(summary), findsOneWidget);
      expect(find.textContaining(zh ? '查看進度和暫停工作' : 'monitor progress and pause work'), findsNothing);
      expect(find.textContaining(zh ? '密碼管理工具' : 'password manager'), findsOneWidget);
      await press(t, zh ? '已有復原碼？登入' : 'Sign in with a recovery code');
      expect(find.byType(TextField), findsOneWidget);
      expect(paths, ['/v1/config']);
      await t.pumpWidget(const SizedBox());
    });

    testWidgets('$lang offline demo works on narrow screens without requests', (t) async {
      t.view.devicePixelRatio = 1;
      t.view.physicalSize = const Size(335, 700);
      addTearDown(t.view.resetPhysicalSize);
      addTearDown(t.view.resetDevicePixelRatio);
      final zh = lang == 'zh';
      final vault = MemoryVault();
      final requests = <String>[];
      final s = Session(
        Relay(
          client: MockClient((r) async {
            requests.add(r.url.path);
            return http.Response('{}', 400);
          }),
        ),
        vault,
      );
      await t.pumpWidget(Aixlarity(s, initialLocale: Locale(lang)));
      await t.pumpAndSettle();
      await press(t, zh ? '離線試用，不用登入' : 'Try demo without signing in');
      expect(s.demo, true);
      expect(s.devices.length, 3);
      final initial = s.devices.first.goal!;
      expect(
        (initial.integrated, initial.total, initial.working, initial.waiting, initial.blocked),
        (8, 16, 3, 3, 2),
      );
      expect(initial.dispatch, {
        DispatchReason.ready: 1,
        DispatchReason.prerequisite: 1,
        DispatchReason.overlap: 1,
      });
      final preview = zh ? '派工預覽' : 'Dispatch preview';
      await press(t, preview);
      expect(find.text(zh ? '檔案範圍重疊' : 'Overlapping files'), findsOneWidget);
      await press(t, preview);
      Future<void> fromTop(String title, {bool confirm = false}) async {
        t.state<ScrollableState>(find.byType(Scrollable).first).position.jumpTo(0);
        await t.pumpAndSettle();
        await press(t, title);
        if (confirm) await press(t, title, last: true);
      }

      final pause = zh ? '暫停' : 'Pause';
      final finish = zh ? '做完手邊工作再停' : 'Finish current work';
      final reset = zh ? '重設' : 'Reset';
      await fromTop(pause, confirm: true);
      final paused = s.devices.first.goal!;
      expect((paused.integrated, paused.working, paused.dispatch[DispatchReason.ready]), (8, 0, 4));

      // The closed-test guide compares both actions from the same starting point.
      // Resuming instead would fill the fourth slot and change the result.
      await fromTop(reset);
      await fromTop(finish, confirm: true);
      final finished = s.devices.first.goal!;
      expect((finished.integrated, finished.working, finished.dispatch[DispatchReason.ready]), (11, 0, 3));
      await fromTop(reset);
      await fromTop(pause, confirm: true);
      await fromTop(zh ? '繼續執行' : 'Resume', confirm: true);
      await fromTop(finish, confirm: true);
      expect(s.devices.first.goal!.integrated, 12);
      await press(t, zh ? '裝置' : 'Devices');
      await press(t, zh ? '新增示範裝置' : 'Add demo desktop');
      expect(s.devices.length, 4);
      await press(t, zh ? '解除連結' : 'Unlink');
      await press(t, zh ? '解除連結' : 'Unlink', last: true);
      expect(s.devices.length, 3);
      await fromTop(reset);
      expect(s.devices.first.goal!.integrated, 8);
      await press(t, zh ? '帳號' : 'Account');
      await press(t, zh ? '返回首頁' : 'Back to start');
      expect(s.signedIn, false);
      expect(requests, isEmpty);
      expect(vault.token, isNull);
    });
  }

  testWidgets(
    'Recovery signup requires saving, then links by full UUID without showing any paid controls',
    (t) async {
      t.view.devicePixelRatio = 1;
      t.view.physicalSize = const Size(390, 844);
      addTearDown(t.view.resetPhysicalSize);
      addTearDown(t.view.resetDevicePixelRatio);
      final vault = MemoryVault();
      final issued = 'Z' * 43;
      final requests = <String>[];
      final s = Session(
        Relay(
          client: MockClient((r) async {
            requests.add(r.url.path);
            final data = switch (r.url.path) {
              '/v1/config' => {'recovery': true, 'email': false, 'billing': false},
              '/v1/auth/register' => {'recovery': issued, 'account': user, 'token': 'session'},
              '/v1/me' => {'account': user, 'devices': []},
              '/v1/pair' => {
                'code': 'ABCDEFGHIJ',
                'expiresAt': DateTime.now().millisecondsSinceEpoch ~/ 1000 + 60,
              },
              _ => {'ok': true},
            };
            return http.Response(jsonEncode(data), 200);
          }),
        ),
        vault,
      );
      await t.pumpWidget(Aixlarity(s, initialLocale: const Locale('en')));
      await t.pumpAndSettle();
      await press(t, 'Sign up free or sign in');
      expect(find.text('Sign in or register by email'), findsNothing);
      await press(t, 'Create a free account');
      expect(vault.token, isNull);
      expect(t.widget<FilledButton>(find.widgetWithText(FilledButton, 'Continue')).onPressed, isNull);
      await t.tap(find.byTooltip('Show'));
      await t.pumpAndSettle();
      expect(find.text(issued), findsOneWidget);
      await press(t, 'I saved this code in my password manager.');
      await press(t, 'Continue');
      expect(vault.token, 'session');
      expect(find.text(issued), findsNothing);
      await press(t, 'Link a desktop');
      await press(t, 'Link desktop');
      expect(find.text('#${user['id']}'), findsOneWidget);
      expect(find.text('ABCDEFGHIJ'), findsOneWidget);
      await t.pageBack();
      await t.pumpAndSettle();
      await press(t, 'Account');
      expect(find.text('#aabbccdd'), findsOneWidget);
      expect(find.text('See store prices'), findsNothing);
      await press(t, 'Delete account');
      await t.enterText(find.byType(TextField), issued);
      await press(t, 'Review deletion');
      await press(t, 'Delete permanently');
      expect(vault.token, isNull);
      expect(requests.last, '/v1/account');
      await t.pumpWidget(const SizedBox());
    },
  );

  testWidgets('Large text, dark mode and language change remain usable', (t) async {
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = const Size(360, 800);
    t.platformDispatcher.textScaleFactorTestValue = 1.65;
    t.platformDispatcher.platformBrightnessTestValue = Brightness.dark;
    addTearDown(t.platformDispatcher.clearTextScaleFactorTestValue);
    addTearDown(t.platformDispatcher.clearPlatformBrightnessTestValue);
    addTearDown(t.view.resetPhysicalSize);
    addTearDown(t.view.resetDevicePixelRatio);
    final s = Session(Relay(client: MockClient((r) async => fail('Should not connect'))), MemoryVault());
    await t.pumpWidget(Aixlarity(s, initialLocale: const Locale('en')));
    await t.pumpAndSettle();
    await t.tap(find.byTooltip('繁體中文'));
    await t.pumpAndSettle();
    expect(find.text('隨時掌握代理進度'), findsOneWidget);
    await press(t, '離線試用，不用登入');
    await press(t, '裝置');
    await press(t, '帳號');
    await press(t, '結束示範');
  });
}
