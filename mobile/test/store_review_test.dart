// Optional macOS-only, offline payment UI preview. Run from mobile/ with
// flutter test --no-pub --dart-define=AIXLARITY_REVIEW_PNG=/tmp/pro-tw.png test/store_review_test.dart
import 'dart:io';
import 'dart:ui' as ui;
import 'package:aixlarity_mobile/main.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'store_fixture.dart';

const _output = String.fromEnvironment('AIXLARITY_REVIEW_PNG');

Future<void> _fonts() async {
  for (final family in ['CupertinoSystemDisplay', 'CupertinoSystemText', 'Roboto']) {
    final loader = FontLoader(family);
    const path = '/System/Library/Fonts/STHeiti Medium.ttc';
    loader.addFont(File(path).readAsBytes().then((bytes) => ByteData.sublistView(bytes)));
    await loader.load();
  }
  final icons = FontLoader('MaterialIcons');
  icons.addFont(rootBundle.load('fonts/MaterialIcons-Regular.otf'));
  await icons.load();
}

void main() {
  testWidgets('iPhone 6.9-inch Taiwan subscription review fixture', (tester) async {
    await tester.runAsync(_fonts);
    debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
    tester.view.physicalSize = const Size(1320, 2868);
    tester.view.devicePixelRatio = 3;
    addTearDown(() {
      tester.view.reset();
      debugDefaultTargetPlatformOverride = null;
    });
    final store = FixtureStore(apple: true);
    final capture = GlobalKey();
    const zh = Locale.fromSubtags(languageCode: 'zh', scriptCode: 'Hant', countryCode: 'TW');
    await tester.pumpWidget(
      RepaintBoundary(
        key: capture,
        child: Aixlarity(store.session(), initialLocale: zh),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.text('帳號'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('查看商店價格'));
    await tester.pumpAndSettle();
    await tester.runAsync(
      () => precacheImage(const AssetImage('assets/mark.png'), tester.element(find.byType(NavigationBar))),
    );
    await tester.pumpAndSettle();
    expect(find.textContaining(r'NT$150').hitTestable(), findsOneWidget);
    expect(find.textContaining(r'NT$1,290').hitTestable(), findsOneWidget);
    expect(store.checkouts, isEmpty);
    final boundary = capture.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: 3);
      final data = (await image.toByteData(format: ui.ImageByteFormat.png))!;
      await File(_output).writeAsBytes(data.buffer.asUint8List());
      image.dispose();
    });
    await tester.pumpWidget(const SizedBox());
    await store.stream.close();
    debugDefaultTargetPlatformOverride = null;
  }, skip: _output.isEmpty || !Platform.isMacOS);
}
