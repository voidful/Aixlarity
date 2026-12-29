import 'dart:async';
import 'dart:convert';

import 'package:aixlarity_mobile/billing.dart';
import 'package:aixlarity_mobile/main.dart';
import 'package:aixlarity_mobile/session.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:in_app_purchase/in_app_purchase.dart';
import 'package:in_app_purchase_android/billing_client_wrappers.dart';
import 'package:in_app_purchase_android/in_app_purchase_android.dart';
import 'package:in_app_purchase_storekit/in_app_purchase_storekit.dart';
import 'package:in_app_purchase_storekit/store_kit_2_wrappers.dart' show SK2SubscriptionPeriodUnit;

import 'store_fixture.dart';

SK2PurchaseDetails ios({
  String owner = ownerId,
  String id = '12345678',
  PurchaseStatus status = PurchaseStatus.purchased,
}) => SK2PurchaseDetails(
  productID: monthly,
  purchaseID: id,
  transactionDate: null,
  appAccountToken: owner.toUpperCase(),
  status: status,
  verificationData: PurchaseVerificationData(
    localVerificationData: 'local-only',
    serverVerificationData: 'jws-not-needed',
    source: 'app_store',
  ),
);

GooglePlayPurchaseDetails play({String owner = ownerId, bool pending = false, bool acknowledged = false}) =>
    GooglePlayPurchaseDetails.fromPurchase(
      PurchaseWrapper(
        orderId: 'not-a-token',
        packageName: 'ai.aixlarity.mobile',
        purchaseTime: 1234,
        purchaseToken: 'play-token',
        signature: 'local-only',
        products: [monthly],
        isAutoRenewing: true,
        originalJson: 'local-only',
        isAcknowledged: acknowledged,
        obfuscatedAccountId: owner,
        purchaseState: pending ? PurchaseStateWrapper.pending : PurchaseStateWrapper.purchased,
      ),
    ).single;

Future<Session> start(FixtureStore store) async {
  final session = store.session();
  addTearDown(() async {
    session.dispose();
    await store.stream.close();
  });
  await session.start();
  await settle();
  return session;
}

Future<void> settle() => Future<void>.delayed(Duration.zero);

Iterable<http.Request> proofs(FixtureStore store) =>
    store.requests.where((r) => r.url.path == '/v1/billing/verify');

void main() {
  test('Only auto-renewing base plans with the displayed period and storefront are eligible', () {
    expect(recurringPlan(applePlan(monthly), apple: true), isTrue);
    expect(recurringPlan(playPlan(yearly), apple: false), isTrue);
    expect(recurringPlan(applePlan(monthly, unit: SK2SubscriptionPeriodUnit.year), apple: true), isFalse);
    expect(recurringPlan(applePlan(yearly, display: ''), apple: true), isFalse);
    expect(recurringPlan(applePlan(yearly), apple: false), isFalse);
    for (final offer in [
      playPlan(monthly, period: 'P1Y'),
      playPlan(yearly, offer: 'intro'),
      playPlan('unknown'),
      playPlan(monthly, recurrence: RecurrenceMode.finiteRecurring),
      playPlan(yearly, recurrence: RecurrenceMode.nonRecurring),
    ]) {
      expect(recurringPlan(offer, apple: false), isFalse);
    }
  });

  for (final apple in [true, false]) {
    final name = apple ? 'apple' : 'google';
    test('$name signed-in account goes to checkout, only minimal proof reaches the relay', () async {
      final shop = FixtureStore(apple: apple);
      final session = await start(shop);
      final billing = session.billing!;
      await billing.load();
      expect(billing.products.keys, unorderedEquals(plans));
      await Future.wait([
        billing.purchase(billing.products[monthly]),
        billing.purchase(billing.products[yearly]),
      ]);
      expect(shop.checkouts.single.applicationUserName, ownerId);
      expect(shop.checkouts.single.productDetails.id, monthly);
      if (!apple) {
        expect((shop.checkouts.single.productDetails as GooglePlayProductDetails).offerToken, 'test-offer');
      }
      final configs = shop.requests.where((r) => r.url.path == '/v1/config');
      expect(configs.length, greaterThanOrEqualTo(2));
      for (final config in configs) {
        expect(config.method, 'GET');
        expect(config.url.query, 'store=$name');
        expect(config.headers.containsKey('authorization'), isFalse);
      }
      expect(session.account!.entitled, isFalse);
      final event = apple ? ios() : play();
      shop.stream.add([event, event]);
      await settle();
      final request = proofs(shop).single;
      expect(request.headers['Authorization'], 'Bearer test-session');
      expect(request.followRedirects, isFalse);
      expect(jsonDecode(request.body), {
        'store': name,
        'productId': monthly,
        'proof': apple ? '12345678' : 'play-token',
      });
      expect(shop.finished, apple ? [event] : isEmpty);
      expect(session.account!.entitled, isTrue);
      await billing.purchase(billing.products[yearly]);
      expect(shop.checkouts, hasLength(1));
    });

    test(
      '$name restore is independent of listings and rejects another account before sending proof',
      () async {
        final shop = FixtureStore(apple: apple)..offers = [];
        final session = await start(shop);
        final billing = session.billing!;
        await billing.purchase(null);
        expect(billing.message, 'nothing_to_restore');
        shop.inventory = [apple ? ios(owner: anotherId, id: '333') : play(owner: anotherId)];
        await billing.purchase(null);
        expect(billing.message, 'wrong_account');
        expect(shop.finished, isEmpty);
        expect(proofs(shop), isEmpty);
        shop.inventory = [apple ? ios(status: PurchaseStatus.restored) : play(acknowledged: true)];
        await billing.purchase(null);
        expect(shop.restores, [ownerId, ownerId, ownerId]);
        expect(proofs(shop), hasLength(1));
        expect(shop.finished, isEmpty);
        expect(session.account!.entitled, isTrue);
        expect(shop.checkouts, isEmpty);
      },
    );

    test('$name checkout recovers an existing monthly subscription instead of also buying annual', () async {
      final shop = FixtureStore(apple: apple);
      final session = await start(shop);
      final billing = session.billing!;
      await billing.load();
      shop.inventory = [apple ? ios(status: PurchaseStatus.restored) : play(acknowledged: true)];
      await billing.purchase(billing.products[yearly]);
      expect(session.account!.entitled, isTrue);
      expect(shop.checkouts, isEmpty);
    });

    test('$name unfinished payments survive a restart', () async {
      final shop = FixtureStore(apple: apple)..inventory = [apple ? ios() : play()];
      final session = await start(shop);
      expect(session.account!.entitled, isTrue);
      expect(proofs(shop), hasLength(1));
      expect(shop.finished, hasLength(apple ? 1 : 0));
    });
  }

  test('Recheck active accounts and server availability immediately before charging', () async {
    for (final disable in [true, false]) {
      final shop = FixtureStore(apple: false);
      final session = await start(shop);
      final billing = session.billing!;
      await billing.load();
      shop.enabled = !disable;
      shop.account = paid;
      await billing.purchase(billing.products[yearly]);
      expect(shop.checkouts, isEmpty);
      if (disable) {
        expect(session.billing, isNull);
        expect(session.billingEnabled, isFalse);
      } else {
        expect(session.account!.entitled, isTrue);
        expect(billing.message, 'already_active');
      }
    }
  });

  test('A stale price, unavailable relay or malformed identity never opens the payment sheet', () async {
    final shop = FixtureStore(apple: true);
    final session = await start(shop);
    final billing = session.billing!;
    await billing.load();
    shop.offers = [applePlan(monthly, display: '€8,99')];
    await billing.purchase(billing.products[monthly]);
    expect(billing.message, 'price_changed');
    expect(billing.products[monthly]!.price, '€8,99');
    shop.intercept = (_) async => http.Response('{"error":"unavailable"}', 503);
    await billing.purchase(billing.products[monthly]);
    expect(billing.message, 'store_failed');
    expect(shop.checkouts, isEmpty);
    final bad = FixtureStore(apple: true)..account = {...free, 'id': 'test@example.invalid'};
    final invalid = await start(bad);
    expect(invalid.billing?.canPurchase ?? false, isFalse);
    expect(bad.checkouts, isEmpty);
  });

  testWidgets('An unanswered checkout allows restore after timeout but cannot be paid twice', (tester) async {
    final shop = FixtureStore(apple: true);
    final session = shop.session();
    await session.start();
    final billing = session.billing!;
    await billing.load();
    await billing.purchase(billing.products[monthly]);
    expect(billing.busy, isTrue);
    await tester.pump(const Duration(seconds: 91));
    expect(billing.busy, isFalse);
    await billing.purchase(null);
    expect(billing.message, 'check_again');
    await billing.purchase(billing.products[yearly]);
    expect(shop.checkouts, hasLength(1));
    session.dispose();
    await shop.stream.close();
  });

  test('Play pending stays pending even if a generic restore marked it restored', () async {
    final shop = FixtureStore(apple: false);
    final session = await start(shop);
    final billing = session.billing!;
    await billing.load();
    shop.inventory = [play(pending: true)..status = PurchaseStatus.restored];
    await billing.purchase(null);
    expect(billing.message, 'payment_pending');
    await billing.purchase(billing.products[yearly]);
    expect(shop.checkouts, isEmpty);
    expect(proofs(shop), isEmpty);
    shop.inventory = [play()];
    session.active(false);
    session.active(true);
    await settle();
    expect(session.account!.entitled, isTrue);
    expect(proofs(shop), hasLength(1));
  });

  test('Play cancellation can arrive without a SKU. A subsequent intentional checkout is allowed.', () async {
    final shop = FixtureStore(apple: false);
    final session = await start(shop);
    final billing = session.billing!;
    await billing.load();
    await billing.purchase(billing.products[monthly]);
    shop.stream.add([
      PurchaseDetails(
        productID: '',
        transactionDate: null,
        status: PurchaseStatus.canceled,
        verificationData: PurchaseVerificationData(
          localVerificationData: '',
          serverVerificationData: '',
          source: 'google_play',
        ),
      ),
    ]);
    await settle();
    expect(billing.message, 'cancelled');
    expect(billing.canPurchase, isTrue);
    expect(proofs(shop), isEmpty);
  });

  test('A failed server check leaves the order unfinished. Restore retries instead of charging.', () async {
    final shop = FixtureStore(apple: true);
    final session = await start(shop);
    final billing = session.billing!;
    await billing.load();
    await billing.purchase(billing.products[monthly]);
    shop.intercept = (_) async => http.Response('{"error":"invalid_receipt"}', 400);
    shop.stream.add([ios()]);
    await settle();
    expect(billing.message, 'unverified');
    expect(shop.finished, isEmpty);
    expect(billing.canPurchase, isFalse);
    expect(session.account!.entitled, isFalse);
    shop.intercept = null;
    shop.inventory = [ios(), ios(owner: anotherId, id: '33')];
    await billing.purchase(null);
    expect(billing.message, 'verified');
    expect(shop.finished, hasLength(1));
    expect(shop.checkouts, hasLength(1));
    expect(session.account!.entitled, isTrue);
  });

  test('Signing out while the relay verifies cannot finish or transfer a receipt', () async {
    final shop = FixtureStore(apple: true);
    final session = await start(shop);
    final waiting = Completer<http.Response>();
    shop.intercept = (r) async => r.url.path.endsWith('/verify') ? waiting.future : shop.respond(r);
    shop.stream.add([ios()]);
    await settle();
    expect(proofs(shop), hasLength(1));
    await session.end();
    waiting.complete(shop.respond(proofs(shop).single));
    await settle();
    expect(session.account, isNull);
    expect(session.billing, isNull);
    expect(shop.finished, isEmpty);
  });

  test('A poll from before the verified purchase cannot switch the account back to free', () async {
    final shop = FixtureStore(apple: true);
    final session = await start(shop);
    final waiting = Completer<http.Response>();
    shop.intercept = (r) async => r.url.path.endsWith('/me') ? waiting.future : shop.respond(r);
    final poll = session.refresh();
    await settle();
    shop.stream.add([ios()]);
    await settle();
    expect(session.account!.entitled, isTrue);
    waiting.complete(http.Response(jsonEncode({'account': free, 'devices': []}), 200));
    await poll;
    expect(session.account!.entitled, isTrue);
  });

  for (final zh in [true, false]) {
    for (final apple in [true, false]) {
      testWidgets('Small screen plan details, terms and restore (zh=$zh, Apple=$apple)', (tester) async {
        tester.view.physicalSize = const Size(320, 640);
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.reset);
        final shop = FixtureStore(apple: apple);
        final session = shop.session();
        await tester.pumpWidget(
          Aixlarity(session, initialLocale: zh ? const Locale('zh') : const Locale('en')),
        );
        await tester.pumpAndSettle();
        Future<void> tapLabel(String label) async {
          final where = find.text(label);
          await tester.ensureVisible(where);
          await tester.pumpAndSettle();
          await tester.tap(where);
          await tester.pumpAndSettle();
        }

        // Opening plans from the free dashboard must never start checkout.
        await tapLabel(zh ? '查看 Pro 方案' : 'View Pro plans');
        expect(find.text(zh ? '免費方案' : 'Free plan'), findsOneWidget);
        expect(shop.checkouts, isEmpty);
        expect(shop.restores, isEmpty);
        await tapLabel(zh ? '查看商店價格' : 'See store prices');
        expect(find.textContaining(apple ? r'NT$150' : '€4,59'), findsOneWidget);
        expect(find.textContaining(apple ? r'NT$1,290' : '€39,99'), findsOneWidget);
        expect(find.textContaining(zh ? '自動續訂' : 'renew automatically'), findsOneWidget);
        expect(find.textContaining(zh ? '24 小時' : '24 hours'), apple ? findsOneWidget : findsNothing);
        expect(find.textContaining('EULA'), apple ? findsOneWidget : findsNothing);
        expect(find.text(zh ? '隱私權政策' : 'Privacy Policy'), findsOneWidget);
        expect(find.textContaining(zh ? '管理或取消訂閱' : 'Manage or cancel'), findsOneWidget);
        await tapLabel(zh ? '回復購買項目' : 'Restore purchases');
        expect(shop.restores, [ownerId]);
        expect(shop.checkouts, isEmpty);
        expect(tester.takeException(), isNull);
        await tester.pumpWidget(const SizedBox());
        await shop.stream.close();
      });
    }
  }
}
