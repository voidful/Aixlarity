// Isolated Worker + a real mobile session and Rust engine. Only the model,
// Pro subscription and device vault are fixtures. No live credentials.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:aixlarity_mobile/model.dart';
import 'package:aixlarity_mobile/relay.dart';
import 'package:aixlarity_mobile/session.dart';
import 'package:flutter_test/flutter_test.dart';

import 'desktop_test.dart' show server, until;
import '../test/session_test.dart' show MemoryVault;

const text = '新增一份說明，保留這行原文。📋';
const model = 'qwen-test';

void main() {
  for (final native in [false, if (const bool.fromEnvironment('AIXLARITY_TEST_PRO')) true]) {
    test(
      '${native ? "Mac preview" : "CLI"} pairs a project, runs in a copy and stops at review',

      () async {
        final phone = Session(Relay(origin: server), MemoryVault());
        addTearDown(phone.dispose);
        await phone.start();
        await phone.config();
        final signup = await phone.register();
        addTearDown(() async {
          if (phone.signedIn) await phone.end(confirm: signup['recovery']);
        });
        await phone.signIn(signup);
        if (!const bool.fromEnvironment('AIXLARITY_TEST_PRO')) {
          await expectLater(
            phone.pair(requests: true),
            throwsA(isA<Failure>().having((e) => e.code, 'reason', 'pro_required')),
          );
          return;
        }
        final cli = File(
          Platform.environment['AIXLARITY_TEST_BINARY'] ?? '../target/debug/aixlarity',
        ).absolute.path;
        final root = await Directory.systemTemp.createTemp('aixlarity-inbox-');
        addTearDown(() => root.delete(recursive: true));
        final repo = await Directory('${root.path}/repo').create();
        final home = await Directory('${root.path}/home').create();
        final fake = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
        addTearDown(() => fake.close(force: true));
        final events = <String>[];
        fake.listen((r) async {
          expect(r.headers.value('authorization'), isNull);
          r.response.headers.contentType = ContentType.json;
          if (r.method == 'GET' && r.uri.path == '/api/tags') {
            r.response.write(
              jsonEncode({
                'models': [
                  {'name': model},
                ],
              }),
            );
          } else {
            expect(r.uri.path, '/v1/chat/completions');
            final payload = jsonDecode(await utf8.decodeStream(r));
            expect(payload['model'], model);
            final prompt = jsonDecode(payload['messages'].last['content']);
            final planner = prompt['schema']['properties'].containsKey('add') == true;
            events.add(planner ? 'plan' : 'work');
            if (planner) expect((prompt['request'] as String).contains(text), isTrue);
            final answer = planner
                ? {
                    'title': 'Guide',
                    'note': 'One document',
                    'change': [],
                    'remove': [],
                    'areas': [],
                    'add': [
                      {
                        'id': 'note',
                        'title': 'Add guide',
                        'instructions': 'Write hello to guide.md',
                        'depends_on': [],
                        'relies_on': [],
                        'promise': '',
                        'write': ['guide.md'],
                        'checks': [
                          {'name': 'Read guide', 'run': 'grep -q hello guide.md'},
                        ],
                      },
                    ],
                  }
                : {
                    'summary': 'Wrote guide',
                    'files': [
                      {'path': 'guide.md', 'content': 'hello\n'},
                    ],
                  };
            r.response.write(
              jsonEncode({
                'model': model,
                'choices': [
                  {
                    'message': {'content': jsonEncode(answer)},
                    'finish_reason': 'stop',
                  },
                ],
              }),
            );
          }
          await r.response.close();
        });
        final env = {
          'HOME': home.path,
          'PATH': '/usr/bin:/bin:/usr/sbin:/sbin',
          'TMPDIR': root.path,
          'LANG': 'en_US.UTF-8',
          'SHELL': '/bin/sh',
          'GIT_CONFIG_NOSYSTEM': '1',
          'GIT_TERMINAL_PROMPT': '0',
          'AIXLARITY_OLLAMA_MODEL': model,
          'AIXLARITY_OLLAMA_PORT': fake.port.toString(),
        };
        Future<void> run(String exe, List<String> args) async {
          final result = await Process.run(
            exe,
            args,
            workingDirectory: repo.path,
            environment: env,
            includeParentEnvironment: false,
          );
          expect(result.exitCode, 0);
        }

        await run('git', ['init', '-q']);
        await File('${repo.path}/README.md').writeAsString('unmodified\n');
        await run('git', ['add', 'README.md']);
        await run('git', [
          '-c',
          'user.email=qa@example.invalid',
          '-c',
          'user.name=Test',
          'commit',
          '-qm',
          'base',
        ]);
        String? displayed;
        final args = ['mobile', '--allow-goals', '--server', server];
        final untrusted = await Process.run(
          cli,
          args,
          workingDirectory: repo.path,
          environment: env,
          includeParentEnvironment: false,
          runInShell: false,
        ).timeout(const Duration(seconds: 8));
        expect(untrusted.exitCode, isNot(0));
        await run(cli, ['trust', 'set', 'trusted']);
        final pair = (await phone.pair(requests: true))!;
        final bridge = await Process.start(
          cli,
          native ? ['app', '--shell'] : args,
          workingDirectory: repo.path,
          environment: {
            ...env,
            if (native) 'AIXLARITY_PHONE_PREVIEW_PORT': Uri.parse(server).port.toString(),
          },
          includeParentEnvironment: false,
        );
        addTearDown(() async {
          bridge.kill(ProcessSignal.sigint);
          await bridge.exitCode.timeout(
            const Duration(seconds: 10),
            onTimeout: () {
              bridge.kill(ProcessSignal.sigkill);
              return bridge.exitCode;
            },
          );
        });
        StreamIterator<String>? replies;
        Future<Json> next(String name) async {
          while (await replies!.moveNext().timeout(const Duration(seconds: 20))) {
            final raw = replies.current;
            expect(raw.contains(pair.code.split('.').last) || raw.contains(text), isFalse);
            final payload = jsonDecode(raw) as Json;
            if (payload['phone'] != null) {
              expect(payload['phone'], name);
              return payload;
            }
          }
          throw StateError('Desktop helper exited unexpectedly');
        }

        if (native) {
          replies = StreamIterator(bridge.stdout.transform(utf8.decoder).transform(const LineSplitter()));
          addTearDown(replies.cancel);
          unawaited(bridge.stderr.drain<void>());
          final path = await repo.resolveSymbolicLinks();
          final request = {'phone': 'begin', 'project': path, 'code': pair.code};
          bridge.stdin.writeln(jsonEncode({...request, 'project': 'not-an-absolute-path'}));
          await next('invalid');
          bridge.stdin.writeln(jsonEncode(request));
          final first = await next('confirm');
          expect(first['project'], path);
          expect(first['account'] == '#${phone.account!.id}', isTrue);
          expect(first['tools'], ['ollama']);
          bridge.stdin.writeln(jsonEncode({'phone': 'end'}));
          await next('ended');
          await phone.refresh();
          expect(phone.devices, isEmpty);
          final again = (await phone.pair(requests: true))!;
          bridge.stdin.writeln(jsonEncode({...request, 'code': again.code}));
          final confirmed = await next('confirm');
          displayed = confirmed['reference'] as String;
          expect(confirmed['confirmation'] != first['confirmation'], isTrue);
          bridge.stdin.writeln(jsonEncode({'phone': 'allow', 'confirmation': first['confirmation']}));
          await Future<void>.delayed(const Duration(milliseconds: 300));
          await phone.refresh();
          expect(phone.devices.single.available, isFalse);
          expect(events, isEmpty);
          bridge.stdin.writeln(jsonEncode({'phone': 'allow', 'confirmation': confirmed['confirmation']}));
          await next('linked');
        } else {
          unawaited(bridge.stdout.drain<void>());
          final prompt = Completer<bool>();
          var account = false, project = false, tools = false;
          bridge.stderr
              .transform(utf8.decoder)
              .transform(const LineSplitter())
              .listen(
                (line) {
                  expect(line.contains(pair.code.split('.').last), isFalse);
                  expect(line.contains(text), isFalse);
                  account |= line == 'Account: #${phone.account?.id}';
                  project |= line.contains('Project permitted') && line.contains('/repo');
                  tools |= line.contains('Tools that may read') && line.contains('ollama');
                  if (line.endsWith('Type yes to share:') && !prompt.isCompleted) {
                    prompt.complete(account && project && tools);
                  }
                },
                onDone: () {
                  if (!prompt.isCompleted) prompt.complete(false);
                },
              );
          bridge.stdin.writeln(pair.code);
          expect(await prompt.future.timeout(const Duration(seconds: 20)), isTrue);
          await phone.refresh();
          expect(phone.devices.single.available, isFalse);
          bridge.stdin.writeln('yes');
        }
        await until(() async {
          await phone.refresh();
          return phone.devices.single.available;
        }, 'Ready heartbeat');
        if (native) {
          expect(phone.devices.single.reference, displayed);
          expect(phone.devices.single.linkName.contains(displayed!), isTrue);
        }
        for (final review in [false, true]) {
          final idle = phone.devices.single;
          expect(phone.hasKey(idle), isTrue);
          final sent = phone.sendGoal(idle, text, review: review);
          await expectLater(phone.sendGoal(idle, text, review: review), throwsA(isA<Failure>()));
          final nonce = await sent;
          expect(phone.devices.single.inbox?.nonce == nonce, isTrue);
          await until(() async {
            await phone.refresh();
            final d = phone.devices.single;
            return d.inbox?.result == 'applied' &&
                d.goal!.state == (review ? 'draft' : 'finished') &&
                d.goal!.total == 1;
          }, 'Expected desktop result');
          final result = phone.devices.single;
          expect(result.goal!.sequence, greaterThan(idle.goal!.sequence));
          expect(result.goal!.integrated, review ? 0 : 1);
          expect(result.available, !review);
          expect(await File('${repo.path}/guide.md').exists(), isFalse);
          expect(await File('${repo.path}/README.md').readAsString(), 'unmodified\n');
          expect(events, review ? ['plan', 'work', 'plan'] : ['plan', 'work']);
          await expectLater(phone.sendGoal(idle, text), throwsA(isA<Failure>()));
        }
        if (native) {
          bridge.stdin.writeln(jsonEncode({'phone': 'end'}));
          await next('ended');
          await phone.refresh();
          await bridge.stdin.close();
          expect(await bridge.exitCode.timeout(const Duration(seconds: 10)), 0);
        } else {
          await phone.act(phone.devices.single, 'unlink');
        }
        expect(phone.devices, isEmpty);
      },
      timeout: const Timeout(Duration(minutes: 2)),
    );
  }
}
