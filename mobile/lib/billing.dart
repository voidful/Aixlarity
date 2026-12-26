import 'dart:async';
import 'dart:io';
import 'package:flutter/foundation.dart';
import 'package:in_app_purchase/in_app_purchase.dart';

import 'model.dart';

const monthly = 'ai.aixlarity.mobile.pro.monthly';
const yearly = 'ai.aixlarity.mobile.pro.yearly';
const plans = {monthly, yearly};

typedef Verify = Future<Account> Function(Json proof);

/// A restore goes through exactly the same server check as a new purchase.
/// Neither the local purchase status nor the product listing grants Pro.
Future<Account?> verifyPurchase(
  PurchaseDetails item, {
  required bool apple,
  required String owner,
  required Verify verify,
  required Future<void> Function(PurchaseDetails) finish,
}) async {
  if (!plans.contains(item.productID) ||
      !{PurchaseStatus.restored, PurchaseStatus.purchased}.contains(item.status)) {
    return null;
  }
  final proof = apple ? item.purchaseID : item.verificationData.serverVerificationData;
  if (proof == null || proof.trim().isEmpty) throw const Failure('unverified');
  final account = await verify({
    'store': apple ? 'apple' : 'google',
    'productId': item.productID,
    'proof': proof,
  });
  if (account.id != owner || !account.entitled) throw const Failure('unverified');
  // The relay acknowledges Google Play after durable recording. Finishing
  // StoreKit here is safe only after checking the matching account.
  if (apple && item.pendingCompletePurchase) await finish(item);
  return account;
}

class Billing extends ChangeNotifier {
  final String owner;
  final Verify verify;
  final ValueChanged<Account> onGrant;
  final InAppPurchase _store = InAppPurchase.instance;
  late final StreamSubscription<void> _listener;
  bool available = false, busy = false, _closed = false;
  Map<String, ProductDetails> products = {};
  String? message;
  Timer? _watchdog;

  Billing(this.owner, this.verify, this.onGrant) {
    _listener = _store.purchaseStream
        .asyncMap(_consume)
        .listen((_) {}, onError: (Object _) => _result('store_failed'));
  }

  void _result(String? state) {
    if (_closed) return;
    _watchdog?.cancel();
    busy = false;
    message = state;
    notifyListeners();
  }

  Future<void> load() async {
    if (busy || _closed) return;
    busy = true;
    notifyListeners();
    try {
      products = {};
      available = await _store.isAvailable().timeout(const Duration(seconds: 12));
      if (!available || _closed) return _result('store_failed');
      final response = await _store.queryProductDetails(plans).timeout(const Duration(seconds: 15));
      products = {
        for (final p in response.productDetails)
          if (plans.contains(p.id)) p.id: p,
      };
      _result(products.isEmpty ? 'store_failed' : null);
    } catch (_) {
      _result('store_failed');
    }
  }

  Future<void> purchase(ProductDetails? item) async {
    if (!available || busy || _closed || item != null && products[item.id] != item) return;
    busy = true;
    message = item == null ? 'restoring' : 'pending';
    notifyListeners();
    // An empty restore can produce no event on some storefronts.
    _watchdog = Timer(const Duration(seconds: 60), () => _result('check_again'));
    try {
      if (item == null) {
        await _store.restorePurchases(applicationUserName: owner);
        if (!_closed && message == 'restoring') _result('restore_requested');
      } else {
        final launched = await _store.buyNonConsumable(
          purchaseParam: PurchaseParam(productDetails: item, applicationUserName: owner),
        );
        if (!launched) _result('store_failed');
      }
    } catch (_) {
      _result('store_failed');
    }
  }

  Future<void> _consume(List<PurchaseDetails> batch) async {
    for (final item in batch) {
      if (_closed || !plans.contains(item.productID)) continue;
      if (item.status == PurchaseStatus.pending) {
        _result('pending');
      } else if (item.status == PurchaseStatus.canceled) {
        _result('cancelled');
      } else if (item.status == PurchaseStatus.error) {
        _result('store_failed');
      } else {
        try {
          final grant = await verifyPurchase(
            item,
            apple: Platform.isIOS,
            owner: owner,
            verify: verify,
            finish: _store.completePurchase,
          );
          if (!_closed && grant != null) {
            onGrant(grant);
            _result('verified');
          }
        } catch (_) {
          _result('unverified');
        }
      }
    }
  }

  @override
  void dispose() {
    _closed = true;
    _watchdog?.cancel();
    _listener.cancel();
    super.dispose();
  }
}
