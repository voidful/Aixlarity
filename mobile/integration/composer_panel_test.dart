// Run from mobile with flutter test integration/composer_panel_test.dart.
// Reuse the locked language, appearance, draft and accessibility profiles.
// These are deterministic widget journeys, not ratings by human subjects.
import 'dart:convert';
import 'dart:io';

import 'package:aixlarity_mobile/main.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import '../test/request_test.dart' show TestPhone;
import '../test/ui_test.dart' show press;

const tasks = [
  'draft',
  'preview',
  'review',
  'send',
  'offline',
  'reconnect',
  'free',
  'rejected',
  'long',
  'multitask',
];
const screens = [Size(320, 568), Size(360, 760), Size(402, 874), Size(844, 390), Size(768, 1024)];
const input = Key('goal-input');
const button = Key('goal-submit');

void main() {
  final panel = jsonDecode(File('../sims/panel.json').readAsStringSync())['people'] as List;
  final editor = find.byKey(input);
  final submit = find.byKey(button);
  const limit = int.fromEnvironment('AIXLARITY_PANEL_COUNT', defaultValue: 200);
  for (final (i, person) in panel.take(limit).indexed) {
    final task = tasks[i % tasks.length];
    final os = (i ~/ 10 + i) % 2 == 0 ? TargetPlatform.iOS : TargetPlatform.android;
    final screen = screens[(i + i ~/ 10) % screens.length];
    final big = person['access'] == 'large-type';
    final zh = person['market'] == 'zh-TW';
    final dark = person['appearance'] == 'dark';
    final key = person['access'] == 'keyboard';
    final scale = big ? 1.65 : 1.0;
    final text = switch (person['brief']) {
      'long' => (zh ? '保留使用者輸入，補上測試。\n' : 'Preserve the typed draft. Add tests.\n') * 40,
      'literal' => '<draft> 🧪 A&B "quote" 2 + 2 = 4',
      'multiline' => zh ? '更新文件\n補上測試' : 'Update docs\nAdd tests',
      _ => zh ? '補上測試' : 'Add tests',
    };
    final name =
        '${person["id"]} $task ${os.name} ${screen.width.toInt()}x${screen.height.toInt()} ${person["market"]} ${person["appearance"]} $scale';
    testWidgets(name, (t) async {
      debugDefaultTargetPlatformOverride = os;
      t.view.devicePixelRatio = 1;
      t.view.physicalSize = screen;
      t.platformDispatcher.textScaleFactorTestValue = scale;
      t.platformDispatcher.platformBrightnessTestValue = dark ? Brightness.dark : Brightness.light;
      addTearDown(t.view.reset);
      addTearDown(t.platformDispatcher.clearTextScaleFactorTestValue);
      addTearDown(t.platformDispatcher.clearPlatformBrightnessTestValue);
      final fixture = TestPhone();
      if (task == 'preview' || task == 'draft') fixture.vault.token = null;
      if (task == 'offline' || task == 'reconnect') fixture.online = false;
      if (task == 'free') fixture.paid = false;
      final session = fixture.make();
      try {
        await t.pumpWidget(Aixlarity(session, initialLocale: Locale(zh ? 'zh' : 'en')));
        await t.pumpAndSettle();
        expect(editor, findsOneWidget);
        expect(editor.hitTestable(), findsOneWidget, reason: 'input hidden');
        await t.tap(editor);
        await t.pumpAndSettle();
        if (!key) {
          t.view.viewInsets = FakeViewPadding(bottom: screen.height < 440 ? 200 : screen.height * .37);
        }
        final prompt = task == 'long'
            ? '🧪' * 1024
            : task == 'review'
            ? 'Plan only\n$text'
            : text;
        await t.enterText(editor, prompt);
        await t.pumpAndSettle();
        expect(t.takeException(), isNull);
        expect(t.widget<TextField>(editor).controller!.text, prompt);
        await t.ensureVisible(submit);
        await t.pumpAndSettle();
        expect(submit.hitTestable(), findsOneWidget, reason: 'submit not reachable');
        expect(t.getSize(submit).height, greaterThanOrEqualTo(44));
        if (task == 'preview' || task == 'free') {
          expect(find.text(zh ? '預覽' : 'Preview'), findsOneWidget);
          await t.tap(submit);
          t.view.resetViewInsets();
          await t.pumpAndSettle();
          expect(find.text(zh ? '交辦預覽' : 'Request preview'), findsOneWidget);
          await press(t, zh ? '繼續編輯' : 'Keep editing');
          expect(t.widget<TextField>(editor).controller!.text, prompt);
          if (task == 'preview') expect(fixture.calls, isEmpty);
        } else if (task == 'draft' || task == 'multitask') {
          t.view.resetViewInsets();
          await t.pumpAndSettle();
          if (task == 'draft') {
            await t.tap(find.byTooltip(zh ? 'English' : '繁體中文'));
            await t.pumpAndSettle();
          } else {
            await press(t, zh ? '裝置' : 'Devices');
            await press(t, zh ? '總覽' : 'Overview');
          }
          expect(t.widget<TextField>(editor).controller!.text, prompt);
        } else {
          if ({'long', 'offline', 'reconnect'}.contains(task)) {
            expect(t.widget<FilledButton>(submit).onPressed, isNull);
            if (task == 'reconnect') {
              fixture.online = true;
              await session.refresh();
              await t.pumpAndSettle();
            }
          }
          if (task != 'long' && task != 'offline') {
            if (task == 'review') expect(find.text(zh ? '規劃' : 'Plan'), findsOneWidget);
            expect(t.widget<FilledButton>(submit).onPressed, isNotNull);
            if (key) {
              await t.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
              await t.sendKeyEvent(LogicalKeyboardKey.enter);
              await t.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
            } else {
              await t.tap(submit);
            }
            t.view.resetViewInsets();
            await t.pumpAndSettle();
            expect(fixture.boxes, hasLength(1));
            expect(t.widget<FilledButton>(submit).onPressed, isNull);
            expect(t.widget<TextField>(editor).controller!.text, prompt);
            fixture.result = task == 'rejected' ? 'denied' : 'applied';
            fixture.sequence++;
            await session.refresh();
            await t.pumpAndSettle();
            expect(t.widget<TextField>(editor).controller!.text, task == 'rejected' ? prompt : '');
            expect(t.takeException(), isNull);
            return;
          }
        }
        expect(fixture.boxes, isEmpty);
        expect(t.takeException(), isNull);
      } finally {
        debugDefaultTargetPlatformOverride = null;
        await t.pumpWidget(const SizedBox());
      }
    });
  }
}
