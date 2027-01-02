// Run explicitly against a disposable wrangler dev instance. No store,
// platform keychain, project files or public account are touched.
import 'package:aixlarity_mobile/model.dart';
import 'package:aixlarity_mobile/relay.dart';
import 'package:aixlarity_mobile/session.dart';
import 'package:flutter_test/flutter_test.dart';
import '../test/session_test.dart' show MemoryVault, machine;

void main() {
  test(
    'Flutter and local Worker agree on pairing, plan limits and revocation',
    () async {
      final relay = Relay(
        origin: const String.fromEnvironment('AIXLARITY_TEST_ORIGIN', defaultValue: 'http://127.0.0.1:8787'),
      );
      final vault = MemoryVault();
      final phone = Session(relay, vault);
      addTearDown(phone.dispose);
      await phone.start();
      await phone.config();
      expect(phone.recoveryEnabled, isTrue);
      expect(phone.billingEnabled, isFalse);
      final signup = await phone.register();
      final recovery = signup['recovery'] as String;
      try {
        await phone.signIn(signup);
        final id = phone.account!.id;
        await phone.end();
        await phone.authenticate(code: recovery);
        expect(phone.account!.id, id);

        final pair = (await phone.pair())!;
        final link = await relay.call(
          'POST',
          'bridge/link',
          body: {'label': '測試裝置', 'allowResume': false, 'code': pair.code},
        );
        expect(link['owner'], '#$id');
        await phone.refresh();
        expect(phone.devices.single.online, isFalse);
        final token = link['token'] as String;
        final status = machine()['status'] as Json;
        status['dispatch'] = {'ready': 1, 'provider_capacity': 1};
        Future<Map<String, dynamic>> heartbeat() => relay.call(
          'POST',
          'bridge/sync',
          token: token,
          body: {'status': status},
        );
        await heartbeat();
        await phone.refresh();
        expect(phone.devices.single.progress?.total, 4);
        expect(phone.devices.single.progress?.integrated, 1);
        const paid = bool.fromEnvironment('AIXLARITY_TEST_PRO');
        expect(phone.account!.entitled, paid);
        if (!paid) {
          expect(phone.devices.single.goal, isNull);
          expect(phone.devices.single.command, isNull);
          await expectLater(phone.act(phone.devices.single, 'pause'), throwsA(isA<Failure>()));
          expect((await heartbeat())['command'], isNull);
          await phone.act(phone.devices.single, 'unlink');
          expect(phone.devices, isEmpty);
          return;
        }
        expect(phone.devices.single.goal!.sequence, 3);
        expect(phone.devices.single.goal!.dispatch, {
          DispatchReason.ready: 1,
          DispatchReason.providerCapacity: 1,
        });
        expect(phone.devices.single.label, '測試裝置');
        await phone.act(phone.devices.single, 'pause');
        expect(phone.devices.single.command!.result, 'pending');
        final command = (await heartbeat())['command'];
        expect(command['action'], 'pause');
        await relay.call(
          'POST',
          'bridge/sync',
          token: token,
          body: {
            'status': machine(
              sequence: 4,
              state: 'paused',
              running: false,
            )['status'],
            'ack': {'id': command['id'], 'result': 'applied'},
          },
        );
        await phone.refresh();
        expect(phone.devices.single.command!.result, 'applied');
        expect(phone.devices.single.goal!.state, 'paused');
        expect(phone.devices.single.goal!.dispatch, isEmpty);
        await phone.act(phone.devices.single, 'unlink');
        expect(phone.devices, isEmpty);
      } finally {
        if (phone.signedIn) {
          await phone.end(confirm: recovery);
        } else {
          await relay.ok('POST', 'delete', body: {'recovery': recovery});
        }
      }
      expect(vault.token, isNull);
    },
  );
}
