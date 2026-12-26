import 'dart:async';
import 'dart:convert';

import 'package:aixlarity_mobile/billing.dart';
import 'package:aixlarity_mobile/model.dart';
import 'package:aixlarity_mobile/relay.dart';
import 'package:aixlarity_mobile/session.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:in_app_purchase/in_app_purchase.dart';
import 'package:in_app_purchase_android/billing_client_wrappers.dart';
import 'package:in_app_purchase_android/in_app_purchase_android.dart';
import 'package:in_app_purchase_storekit/in_app_purchase_storekit.dart';
import 'package:in_app_purchase_storekit/store_kit_2_wrappers.dart' hide Storefront;

const ownerId = 'aabbccdd-0000-4111-9111-111111111111';
const anotherId = '11223344-0000-4111-9111-222222222222';
const free = {'id': ownerId, 'email': null, 'pro': false, 'expiresAt': null};
Json get paid => {...free, 'pro': true, 'expiresAt': now + 600};

class _FixtureVault implements Vault {
  @override
  Future<String?> load() async => 'test-session';
  @override
  Future<void> save(String? value) async {}
}

AppStoreProduct2Details applePlan(String id, {String? display, SK2SubscriptionPeriodUnit? unit}) =>
    AppStoreProduct2Details.fromSK2Product(
      SK2Product(
        id: id,
        displayName: 'Aixlarity Pro',
        displayPrice: display ?? (id == monthly ? r'NT$150' : r'NT$1,290'),
        description: '',
        price: id == monthly ? 150 : 1290,
        type: SK2ProductType.autoRenewable,
        priceLocale: SK2PriceLocale(currencyCode: 'TWD', currencySymbol: r'NT$'),
        subscription: SK2SubscriptionInfo(
          subscriptionGroupID: 'fixture',
          promotionalOffers: [],
          subscriptionPeriod: SK2SubscriptionPeriod(
            value: 1,
            unit: unit ?? (id == monthly ? SK2SubscriptionPeriodUnit.month : SK2SubscriptionPeriodUnit.year),
          ),
        ),
      ),
    );

GooglePlayProductDetails playPlan(String id, {String? period, String? offer, RecurrenceMode? recurrence}) =>
    GooglePlayProductDetails.fromProductDetails(
      ProductDetailsWrapper(
        productId: id,
        title: 'Pro',
        name: 'Pro',
        description: '',
        productType: ProductType.subs,
        subscriptionOfferDetails: [
          SubscriptionOfferDetailsWrapper(
            basePlanId: 'fixture',
            offerId: offer,
            offerTags: [],
            offerIdToken: 'test-offer',
            pricingPhases: [
              PricingPhaseWrapper(
                billingCycleCount: 0,
                billingPeriod: period ?? (id == monthly ? 'P1M' : 'P1Y'),
                formattedPrice: id == monthly ? '€4,59' : '€39,99',
                priceAmountMicros: id == monthly ? 4590000 : 39990000,
                priceCurrencyCode: 'EUR',
                recurrenceMode: recurrence ?? RecurrenceMode.infiniteRecurring,
              ),
            ],
          ),
        ],
      ),
    ).single;

class FixtureStore extends Storefront {
  FixtureStore({required super.apple});
  final stream = StreamController<List<PurchaseDetails>>.broadcast();
  final checkouts = <PurchaseParam>[];
  final restores = <String>[];
  final finished = <PurchaseDetails>[];
  final requests = <http.Request>[];
  List<PurchaseDetails> inventory = [];
  late List<ProductDetails> offers = [for (final id in plans) apple ? applePlan(id) : playPlan(id)];
  bool enabled = true;
  Json account = free;
  Future<http.Response> Function(http.Request)? intercept;

  Session session() {
    final relay = Relay(
      client: MockClient((request) async {
        requests.add(request);
        if (intercept != null) return intercept!(request);
        return respond(request);
      }),
    );
    return Session(relay, _FixtureVault(), storefront: this);
  }

  http.Response respond(http.Request request) {
    final result = switch (request.url.path) {
      '/v1/me' => {'account': account, 'devices': []},
      '/v1/config' => {'recovery': true, 'billing': enabled, 'email': false},
      '/v1/billing/verify' => {'account': account = paid},
      '/v1/logout' => {'ok': true},
      _ => throw StateError('Unexpected API request'),
    };
    return http.Response(jsonEncode(result), 200);
  }

  @override
  Stream<List<PurchaseDetails>> get updates => stream.stream;
  @override
  Future<List<ProductDetails>> prices() async => offers;
  @override
  Future<List<PurchaseDetails>> current(String owner, {required bool restore}) async {
    if (restore) restores.add(owner);
    return inventory;
  }

  @override
  Future<bool> buy(PurchaseParam param) async {
    checkouts.add(param);
    return true;
  }

  @override
  Future<void> finish(PurchaseDetails item) async => finished.add(item);
}
