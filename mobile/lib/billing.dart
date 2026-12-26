import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:in_app_purchase/in_app_purchase.dart';
import 'package:in_app_purchase_android/billing_client_wrappers.dart';
import 'package:in_app_purchase_android/in_app_purchase_android.dart';
import 'package:in_app_purchase_storekit/in_app_purchase_storekit.dart';

import 'model.dart';
import 'storefront.dart';

export 'storefront.dart';

typedef Verify = Future<Account> Function(Json proof);

// StoreKit silently drops a malformed UUID. Only the relay's opaque random
// account identifier may be passed to either store, never an email or token.
final _uuid = RegExp(r'^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$');

bool _pending(PurchaseDetails item) =>
    item.status == PurchaseStatus.pending ||
    item is GooglePlayPurchaseDetails &&
        item.billingClientPurchase.purchaseState == PurchaseStateWrapper.pending;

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
      _pending(item) ||
      !{PurchaseStatus.restored, PurchaseStatus.purchased}.contains(item.status)) {
    return null;
  }
  if (item is SK2PurchaseDetails && !apple ||
      item is GooglePlayPurchaseDetails &&
          (apple || item.billingClientPurchase.purchaseState != PurchaseStateWrapper.purchased)) {
    throw const Failure('unverified');
  }
  final binding = switch (item) {
    SK2PurchaseDetails() => item.appAccountToken,
    GooglePlayPurchaseDetails() => item.billingClientPurchase.obfuscatedAccountId,
    _ => null,
  };
  // Some store callbacks omit this field. The relay always requires it in
  // the authenticated store response, even when we cannot check it here.
  if (binding != null && binding.toLowerCase() != owner) throw const Failure('wrong_account');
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
  final Storefront shop;
  final String owner;
  final Verify verify;
  final ValueChanged<Account> onGrant;
  final bool Function() entitled;
  final Future<void> Function() beforeBuy;
  late final StreamSubscription<void> _listener;
  bool busy = false, _closed = false, _held = false;
  Map<String, ProductDetails> products = {};
  String? message;
  Timer? _watchdog;
  int _revision = 0;

  Billing(
    this.owner,
    this.verify,
    this.onGrant, {
    required this.shop,
    required this.entitled,
    required this.beforeBuy,
  }) {
    _listener = shop.updates
        .asyncMap(_consume)
        .listen((_) {}, onError: (Object _) => _result('store_failed'));
  }

  bool get canPurchase => !_closed && !busy && !_held && !entitled() && _uuid.hasMatch(owner);

  int _begin(String? state) {
    _watchdog?.cancel();
    busy = true;
    message = state;
    final revision = ++_revision;
    notifyListeners();
    return revision;
  }

  void _result(String? state) {
    if (_closed) return;
    _revision++;
    _watchdog?.cancel();
    busy = false;
    message = state;
    notifyListeners();
  }

  Future<Map<String, ProductDetails>> _prices() async {
    final items = await shop.prices().timeout(const Duration(seconds: 15));
    return {
      for (final p in items)
        if (recurringPlan(p, apple: shop.apple)) p.id: p,
    };
  }

  Future<void> load() async {
    if (!canPurchase) return;
    final revision = _begin(null);
    try {
      final prices = await _prices();
      if (_closed || revision != _revision) return;
      products = prices;
      _result(products.isEmpty ? 'store_failed' : null);
    } catch (_) {
      if (revision == _revision) _result('store_failed');
    }
  }

  /// A process can be killed between payment and delivery. On return, only
  /// retry unfinished orders. An explicit restore also checks completed ones.
  Future<void> reconcile() async {
    if (busy || _closed || !_uuid.hasMatch(owner)) return;
    final revision = _revision;
    try {
      final inventory = await shop.current(owner, restore: false).timeout(const Duration(seconds: 15));
      if (_closed || revision != _revision) return;
      await _consume(inventory.where((item) => item.pendingCompletePurchase || _pending(item)).toList());
    } catch (_) {
      // A temporary inventory error must not interrupt free desktop controls.
    }
  }

  Future<void> purchase(ProductDetails? item) async {
    if (busy || _closed || !_uuid.hasMatch(owner)) return;
    if (item != null && (!canPurchase || !identical(products[item.id], item))) return;
    final revision = _begin(item == null ? 'restoring' : 'checking_plan');
    try {
      final inventory = await shop
          .current(owner, restore: item == null)
          .timeout(Duration(seconds: item == null ? 90 : 15));
      if (_closed || revision != _revision) return;
      final existing = inventory.where((entry) => plans.contains(entry.productID)).toList();
      if (existing.isNotEmpty) return _consume(existing);
      if (item == null) {
        // A deferred payment (e.g. Ask to Buy) may not be in the inventory
        // yet. An empty restore alone cannot clear a pending checkout.
        return _result(_held ? 'check_again' : 'nothing_to_restore');
      }
      // Play offers can change between listing and checkout. A new price
      // requires a fresh tap, and a newly active account must not pay twice.
      final prices = await _prices();
      if (_closed || revision != _revision) return;
      products = prices;
      final current = prices[item.id];
      if (current == null) return _result('store_failed');
      if (current.price != item.price ||
          current.currencyCode != item.currencyCode ||
          current.rawPrice != item.rawPrice) {
        return _result('price_changed');
      }
      await beforeBuy();
      if (_closed || revision != _revision) return;
      if (entitled()) return _result('already_active');
      _held = true;
      message = 'pending';
      notifyListeners();
      // A timeout releases Restore, never a second checkout.
      _watchdog = Timer(const Duration(seconds: 90), () => _result('check_again'));
      // The StoreKit 2 adapter maps applicationUserName to appAccountToken.
      // Play maps it to obfuscatedAccountId and uses the selected offer token.
      final launched = await shop.buy(PurchaseParam(productDetails: current, applicationUserName: owner));
      if (!_closed && revision == _revision && !launched) {
        _held = false;
        _result('store_failed');
      }
    } catch (_) {
      if (revision == _revision) _result(_held ? 'check_again' : 'store_failed');
    }
  }

  Future<void> _consume(List<PurchaseDetails> batch) async {
    if (_closed) return;
    // Google can return a cancellation or an error with no order or SKU.
    final items = batch
        .where(
          (item) =>
              plans.contains(item.productID) ||
              (_held &&
                  item.productID.isEmpty &&
                  {PurchaseStatus.error, PurchaseStatus.canceled}.contains(item.status)),
        )
        .toList();
    if (items.isEmpty) return;
    final revision = _begin('checking_plan');
    Account? verified;
    String? error;
    var pending = false;
    final seen = <(String, String?)>{};
    for (final item in items) {
      if (_closed || revision != _revision) return;
      if (_pending(item)) {
        pending = true;
      } else if (item.status == PurchaseStatus.canceled) {
        error ??= 'cancelled';
      } else if (item.status == PurchaseStatus.error) {
        error ??= 'store_failed';
      } else {
        final key = (
          item.productID,
          shop.apple ? item.purchaseID : item.verificationData.serverVerificationData,
        );
        if (!seen.add(key)) continue;
        try {
          final grant = await verifyPurchase(
            item,
            apple: shop.apple,
            owner: owner,
            verify: verify,
            finish: shop.finish,
          );
          if (grant != null) verified = grant;
        } catch (e) {
          error = e is Failure && e.code == 'wrong_account' ? 'wrong_account' : 'unverified';
        }
      }
    }
    if (_closed || revision != _revision) return;
    if (verified != null) {
      _held = false;
      onGrant(verified);
      _result('verified');
    } else {
      _held = pending || error == 'unverified' || error == 'wrong_account';
      _result(pending ? 'payment_pending' : error);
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
