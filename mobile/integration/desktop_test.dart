// Opt-in end-to-end test. Use a disposable loopback Worker and the real
// packaged CLI. The agent, secure vault and Pro subscription are simulated.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:aixlarity_mobile/model.dart';
import 'package:aixlarity_mobile/relay.dart';
import 'package:aixlarity_mobile/session.dart';
import 'package:flutter_test/flutter_test.dart';

import '../test/session_test.dart' show MemoryVault;

const server = String.fromEnvironment('AIXLARITY_TEST_ORIGIN', defaultValue: 'http://127.0.0.1:8787');

Future<void> until(Future<bool> Function() ready, String failure) async {
  final clock = Stopwatch()..start();
  while (clock.elapsed < const Duration(seconds: 30)) {
    if (await ready()) return;
    await Future<void>.delayed(const Duration(milliseconds: 500));
  }
  fail(failure);
}

void main() {
  test(
    'The Flutter session receives progress and only Pro can pause the paired CLI',
    () async {
      final cli = File(
        Platform.environment['AIXLARITY_TEST_BINARY'] ?? '../target/debug/aixlarity',
      ).absolute.path;
      final root = await Directory.systemTemp.createTemp('aixlarity-phone-');
      addTearDown(() => root.delete(recursive: true));
      final project = await Directory('${root.path}/repo').create();
      final home = await Directory('${root.path}/home').create();
      // Do not inherit the developer's credentials or trust any real workspace.
      final env = {
        'HOME': home.path,
        'PATH': Platform.environment['PATH']!,
        'GIT_CONFIG_NOSYSTEM': '1',
        'GIT_TERMINAL_PROMPT': '0',
        'AIXLARITY_TRUST': '1',
      };
      Future<ProcessResult> run(String program, List<String> args) => Process.run(
        program,
        args,
        workingDirectory: project.path,
        environment: env,
        includeParentEnvironment: false,
      );
      Future<Process> start(List<String> args) async {
        final child = await Process.start(
          cli,
          args,
          workingDirectory: project.path,
          environment: env,
          includeParentEnvironment: false,
        );
        unawaited(child.stdout.drain<void>());
        addTearDown(() async {
          child.kill(ProcessSignal.sigint);
          await child.exitCode.timeout(
            const Duration(seconds: 8),
            onTimeout: () {
              child.kill(ProcessSignal.sigkill);
              return child.exitCode;
            },
          );
        });
        return child;
      }

      expect((await run('git', ['init', '-q'])).exitCode, 0);
      expect(
        (await run('git', [
          '-c',
          'user.name=Test',
          '-c',
          'user.email=test@example.org',
          'commit',
          '--allow-empty',
          '-qm',
          'base',
        ])).exitCode,
        0,
      );
      expect((await run(cli, ['trust', 'set', 'trusted'])).exitCode, 0);
      final plan = File('${root.path}/goal.json');
      await plan.writeAsString(
        jsonEncode({
          'title': 'private-demo',
          'executor': 'fake',
          'limits': {'workers': 1},
          'tickets': [
            for (final id in ['private-first', 'private-next'])
              {
                'id': id,
                'title': id,
                'instructions': 'sleep 120000\nwrite $id file',
                'mandate': {
                  'write': [id],
                },
                'checks': [
                  {'name': 'written', 'run': 'test -s $id'},
                ],
                if (id == 'private-next') 'depends_on': ['private-first'],
              },
          ],
        }),
      );
      final runner = await start(['goal', 'run', plan.path, '--yes']);
      unawaited(runner.stderr.drain<void>());
      Future<Json> current() async {
        final result = await run(cli, ['goal', 'status', '--json']);
        return result.exitCode == 0 ? jsonDecode(result.stdout as String) as Json : {};
      }

      await until(() async => (await current())['counts']?['working'] == 1, 'Fake goal never started');
      final id = (await current())['id'] as String;

      final phone = Session(Relay(origin: server), MemoryVault());
      addTearDown(phone.dispose);
      await phone.start();
      await phone.config();
      final signup = await phone.register();
      final recovery = signup['recovery'] as String;
      addTearDown(() async {
        if (phone.signedIn) {
          await phone.end(confirm: recovery);
        } else {
          await Relay(origin: server).ok('POST', 'delete', body: {'recovery': recovery});
        }
      });
      await phone.signIn(signup);
      final pair = (await phone.pair())!;
      final bridge = await start(['mobile', id, '--server', server]);
      // Never print the pairing code, recovery secret or account identifier.
      final prompt = Completer<bool>();
      var matched = false;
      bridge.stderr.transform(utf8.decoder).transform(const LineSplitter()).listen((line) {
        if (line == 'Account: #${phone.account!.id}') matched = true;
        if (line.endsWith('Type yes to share:') && !prompt.isCompleted) {
          prompt.complete(matched);
        }
      });
      bridge.stdin.writeln(pair.code);
      expect(await prompt.future.timeout(const Duration(seconds: 12)), isTrue);
      await phone.refresh();
      expect(phone.devices.single.goal, isNull);
      bridge.stdin.writeln('yes');
      await until(() async {
        await phone.refresh();
        return phone.devices.single.progress != null;
      }, 'Missing first heartbeat');
      final before = phone.devices.single;
      const paid = bool.fromEnvironment('AIXLARITY_TEST_PRO');
      expect(phone.account!.entitled, paid);
      expect(before.allows('resume', phone.account!), isFalse);
      if (paid) {
        expect(before.goal!.working, 1);
        expect(before.goal!.dispatch, {DispatchReason.prerequisite: 1});
        await phone.act(before, 'pause');
        await until(() async {
          await phone.refresh();
          final after = phone.devices.single;
          return after.command?.result == 'applied' && after.goal?.state == 'paused';
        }, 'No confirmed pause');
        expect((await current())['state'], 'paused');
      } else {
        expect(before.goal, isNull);
        expect(before.progress!.integrated, 0);
        await expectLater(phone.act(before, 'pause'), throwsA(isA<Failure>()));
        expect((await current())['state'], 'running');
      }
      expect(phone.devices.single.allows('resume', phone.account!), isFalse);
      await phone.act(phone.devices.single, 'unlink');
      expect(phone.devices, isEmpty);
      expect(await bridge.exitCode.timeout(const Duration(seconds: 22)), 0);
    },
    timeout: const Timeout(Duration(minutes: 2)),
  );
}
