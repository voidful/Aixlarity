import 'package:aixlarity_mobile/billing.dart';
import 'package:aixlarity_mobile/model.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:in_app_purchase/in_app_purchase.dart';

PurchaseDetails order(PurchaseStatus status, {String sku = monthly, String? transaction = '123456'}) =>
    PurchaseDetails(
      productID: sku,
      purchaseID: transaction,
      transactionDate: null,
      status: status,
      verificationData: PurchaseVerificationData(
        localVerificationData: 'local',
        serverVerificationData: 'purchase-token',
        source: 'mock',
      ),
    )..pendingCompletePurchase = true;

void main() {
  for (final apple in [true, false]) {
    for (final status in [PurchaseStatus.purchased, PurchaseStatus.restored]) {
      test('${apple ? 'Apple' : 'Google'} $status asks the server first', () async {
        final steps = <String>[];
        final result = await verifyPurchase(
          order(status),
          apple: apple,
          owner: 'owner',
          verify: (proof) async {
            expect(proof, {
              'store': apple ? 'apple' : 'google',
              'productId': monthly,
              'proof': apple ? '123456' : 'purchase-token',
            });
            steps.add('verified');
            return Account('owner', null, true, now + 50);
          },
          finish: (_) async => steps.add('finished'),
        );
        expect(result!.entitled, isTrue);
        expect(steps, apple ? ['verified', 'finished'] : ['verified']);
      });
    }
  }

  test('Never grant or finish when verification fails, expires or belongs to someone else', () async {
    for (final account in [
      null,
      Account('owner', null, false, null),
      Account('other', null, true, now + 600),
      Account('owner', null, true, now - 1),
    ]) {
      await expectLater(
        verifyPurchase(
          order(PurchaseStatus.restored),
          apple: true,
          owner: 'owner',
          verify: (_) async => account ?? (throw const Failure('unavailable')),
          finish: (_) async => fail('must not finish'),
        ),
        throwsA(isA<Failure>()),
      );
    }
    await expectLater(
      verifyPurchase(
        order(PurchaseStatus.purchased, transaction: null),
        apple: true,
        owner: 'owner',
        verify: (_) async => fail('Missing Apple ID must not send a receipt'),
        finish: (_) async => fail('must not finish'),
      ),
      throwsA(isA<Failure>()),
    );
  });

  test('Pending, cancelled and unknown products never trigger verification', () async {
    for (final item in [
      order(PurchaseStatus.canceled),
      order(PurchaseStatus.pending),
      order(PurchaseStatus.error),
      order(PurchaseStatus.purchased, sku: 'unknown'),
    ]) {
      expect(
        await verifyPurchase(
          item,
          apple: false,
          owner: 'owner',
          verify: (_) async => fail('must not verify'),
          finish: (_) async => fail('must not finish'),
        ),
        isNull,
      );
    }
  });
}
