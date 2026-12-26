import 'dart:io';

import 'package:in_app_purchase/in_app_purchase.dart';
import 'package:in_app_purchase_android/billing_client_wrappers.dart';
import 'package:in_app_purchase_android/in_app_purchase_android.dart';
import 'package:in_app_purchase_storekit/in_app_purchase_storekit.dart';
import 'package:in_app_purchase_storekit/store_kit_2_wrappers.dart';

import 'model.dart';

const monthly = 'ai.aixlarity.mobile.pro.monthly';
const yearly = 'ai.aixlarity.mobile.pro.yearly';
const plans = {monthly, yearly};

/// Only show a price that describes every renewal. Play lists each offer
/// separately, with the first phase (sometimes a trial) as its display price.
bool recurringPlan(ProductDetails product, {required bool apple}) {
  if (!plans.contains(product.id) ||
      !product.rawPrice.isFinite ||
      product.rawPrice <= 0 ||
      product.price.trim().isEmpty ||
      product.currencyCode.trim().isEmpty) {
    return false;
  }
  final month = product.id == monthly;
  if (apple) {
    if (product is! AppStoreProduct2Details || product.sk2Product.type != SK2ProductType.autoRenewable) {
      return false;
    }
    final period = product.sk2Product.subscription?.subscriptionPeriod;
    return period?.value == 1 &&
        period?.unit == (month ? SK2SubscriptionPeriodUnit.month : SK2SubscriptionPeriodUnit.year);
  }
  if (product is! GooglePlayProductDetails) return false;
  final index = product.subscriptionIndex, offers = product.productDetails.subscriptionOfferDetails;
  if (index == null || offers == null || index < 0 || index >= offers.length) return false;
  final offer = offers[index];
  if (offer.offerId != null ||
      offer.installmentPlanDetails != null ||
      offer.offerIdToken.isEmpty ||
      offer.pricingPhases.length != 1) {
    return false;
  }
  final phase = offer.pricingPhases.single;
  return phase.recurrenceMode == RecurrenceMode.infiniteRecurring &&
      phase.billingPeriod == (month ? 'P1M' : 'P1Y');
}

/// Keep the platform boundary small. Tests exercise real product wrappers
/// without initializing a payment queue or connecting to either store.
class Storefront {
  final bool apple;
  Storefront({bool? apple}) : apple = apple ?? Platform.isIOS;

  InAppPurchase get _store => InAppPurchase.instance;
  Stream<List<PurchaseDetails>> get updates => _store.purchaseStream;

  Future<List<ProductDetails>> prices() async {
    if (!await _store.isAvailable()) throw const Failure('store_failed');
    final response = await _store.queryProductDetails(plans);
    if (response.error != null) throw const Failure('store_failed');
    return response.productDetails;
  }

  Future<bool> buy(PurchaseParam param) => _store.buyNonConsumable(purchaseParam: param);

  Future<void> finish(PurchaseDetails item) => _store.completePurchase(item);

  /// Use the same inventory for an explicit restore and a duplicate check.
  /// The latter must never prompt for credentials. Play's generic restore
  /// rewrites even pending payments to "restored", so query their raw state.
  Future<List<PurchaseDetails>> current(String owner, {required bool restore}) async {
    if (!apple) {
      final play = _store.getPlatformAddition<InAppPurchaseAndroidPlatformAddition>();
      final result = await play.queryPastPurchases(applicationUserName: owner);
      if (result.error != null) throw const Failure('store_failed');
      return result.pastPurchases;
    }
    if (restore) await AppStore().sync();
    final current = await SK2Transaction.currentEntitlements();
    if (current.isEmpty) return [];
    final unfinished = (await SK2Transaction.unfinishedTransactions()).map((tx) => tx.id).toSet();
    return [
      for (final tx in current)
        SK2PurchaseDetails(
          productID: tx.productId,
          purchaseID: tx.id,
          appAccountToken: tx.appAccountToken,
          transactionDate: tx.purchaseDate,
          status: unfinished.contains(tx.id) ? PurchaseStatus.purchased : PurchaseStatus.restored,
          verificationData: PurchaseVerificationData(
            source: 'app_store',
            localVerificationData: '',
            serverVerificationData: tx.receiptData ?? '',
          ),
        ),
    ];
  }
}
