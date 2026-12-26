import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'common.dart';
import 'model.dart';
import 'session.dart';

enum _Step { choose, recovery, email, otp, save }

class AccessPage extends StatefulWidget {
  const AccessPage(this.session, {super.key, this.deleting = false});
  final Session session;
  final bool deleting;
  @override
  State<AccessPage> createState() => _AccessPageState();
}

class _AccessPageState extends State<AccessPage> {
  final _email = TextEditingController();
  final _secret = TextEditingController();
  Session get s => widget.session;
  bool get deleting => widget.deleting;
  bool saving = false, loaded = false, saved = false, visible = false;
  String? problem;
  Json? registration;
  _Step step = _Step.choose;

  @override
  void initState() {
    super.initState();
    if (deleting) _email.text = s.account?.email ?? '';
    _load();
  }

  Future<void> _load() async {
    await _run(() async {
      await s.config();
      if (!mounted) return;
      loaded = true;
      if (deleting) step = s.account?.email == null ? _Step.recovery : _Step.email;
    });
  }

  @override
  void dispose() {
    registration = null;
    _email.dispose();
    _secret.dispose();
    super.dispose();
  }

  Future<void> _run(Future<void> Function() work) async {
    if (saving) return;
    setState(() {
      saving = true;
      problem = null;
    });
    try {
      await work();
    } catch (e) {
      problem = issue(e);
      // The service deliberately uses one rejection for both secrets. Only
      // this screen knows whether requesting a fresh email code is possible.
      if (problem == 'invalid_code' && step == _Step.recovery) problem = 'invalid_recovery';
    } finally {
      if (mounted) setState(() => saving = false);
    }
  }

  void _step(_Step next) {
    setState(() {
      step = next;
      problem = null;
      visible = false;
      _secret.clear();
    });
  }

  Future<void> _submit() => _run(() async {
    final code = _secret.text.trim();
    final email = _email.text.trim();
    if (step == _Step.choose) {
      final data = await s.register();
      if (!mounted) return;
      registration = data;
      _step(_Step.save);
      return;
    }
    if (step == _Step.email) {
      if (!RegExp(r'^[^\s@]+@[^\s@]+\.[^\s@]+$').hasMatch(email)) {
        throw const Failure('invalid_email');
      }
      await s.sendEmail(email);
      if (mounted) _step(_Step.otp);
      return;
    }
    if (step == _Step.save) {
      if (!saved || registration == null) return;
      await s.signIn(registration!);
    } else {
      if (step == _Step.otp ? code.length != 6 : code.isEmpty) throw const Failure('invalid_code');
      if (deleting) {
        final c = context;
        if (!await confirm(
          c,
          c.t('永久刪除帳號？', 'Delete your account permanently?'),
          c.t(
            '帳號與裝置連結會一併移除。商店訂閱須另外取消。',
            'Your account and links will be removed. Cancel any subscription separately in your store.',
          ),
          c.t('永久刪除', 'Delete permanently'),
          destructive: true,
        )) {
          return;
        }
        if (!mounted) return;
        await s.end(confirm: code);
      } else {
        await s.authenticate(email: step == _Step.otp ? email : null, code: code);
      }
    }
    if (mounted) Navigator.of(context).popUntil((route) => route.isFirst);
  });

  @override
  Widget build(BuildContext c) {
    final reset = !deleting && step != _Step.choose && step != _Step.save;
    final otp = step == _Step.otp;
    final save = step == _Step.save;
    final title = deleting
        ? c.t('刪除帳號', 'Delete account')
        : switch (step) {
            _Step.choose => c.t('登入或註冊', 'Sign in or register'),
            _Step.save => c.t('儲存復原碼', 'Save your recovery code'),
            _Step.recovery => c.t('使用復原碼登入', 'Sign in with a recovery code'),
            _Step.email => c.t('使用電子郵件', 'Use email'),
            _Step.otp => c.t('查看電子郵件', 'Check your inbox'),
          };
    return PopScope(
      canPop: !saving && !save,
      child: Scaffold(
        appBar: AppBar(automaticallyImplyLeading: !save && !saving, title: const Text('Aixlarity')),
        body: PageBody(
          children: [
            Text(title, style: c.text.headlineMedium),
            const SizedBox(height: 16),
            if (deleting)
              Notice(
                c.t(
                  '刪除後無法復原。此操作不會停止電腦上的工作，也不會取消商店訂閱。',
                  'Deletion is permanent. Running goals and store subscriptions are not cancelled.',
                ),
                urgent: true,
              ),
            if (!loaded && !saving) OutlinedButton(onPressed: _load, child: Text(c.t('重試', 'Retry'))),
            if (loaded && step == _Step.choose) ...[
              if (s.recoveryEnabled)
                Panel(
                  children: [
                    Icon(Icons.key_rounded, size: 36, color: c.colors.primary),
                    const SizedBox(height: 12),
                    Text(c.t('免信箱，免費使用', 'Start free without email'), style: c.text.titleLarge),
                    const SizedBox(height: 8),
                    Text(
                      c.t(
                        '連結一台電腦，就能查看進度和暫停工作。建立帳號後，請把復原碼存進密碼管理工具。',
                        'Link one desktop to monitor progress and pause work. Save your recovery code in a password manager.',
                      ),
                    ),
                    const SizedBox(height: 18),
                    FilledButton(
                      onPressed: saving ? null : _submit,
                      child: Text(c.t('建立免費帳號', 'Create a free account')),
                    ),
                    TextButton(
                      onPressed: saving ? null : () => _step(_Step.recovery),
                      child: Text(c.t('已有復原碼？登入', 'Sign in with a recovery code')),
                    ),
                  ],
                ),
              if (!s.recoveryEnabled)
                OutlinedButton(
                  onPressed: saving ? null : () => _step(_Step.recovery),
                  child: Text(c.t('已有復原碼？登入', 'Sign in with a recovery code')),
                ),
              if (s.emailEnabled) ...[
                const SizedBox(height: 14),
                OutlinedButton.icon(
                  onPressed: saving ? null : () => _step(_Step.email),
                  icon: const Icon(Icons.mail_outline),
                  label: Text(c.t('以電子郵件登入或註冊', 'Sign in or register by email')),
                ),
              ],
              if (!s.emailEnabled && !s.recoveryEnabled)
                Notice(
                  c.t('目前暫停註冊，仍可用原本的復原碼登入。', 'Registration is paused. Existing recovery codes still work.'),
                ),
            ],
            if (loaded && step == _Step.email) ...[
              if (deleting && !s.emailEnabled)
                Notice(c.t('電子郵件驗證暫時無法使用。', 'Email verification is currently unavailable.'))
              else ...[
                Text(c.t('我們會寄一組 6 位數驗證碼到你的信箱。', 'We’ll email you a six-digit code.')),
                const SizedBox(height: 20),
                TextField(
                  controller: _email,
                  readOnly: deleting,
                  keyboardType: TextInputType.emailAddress,
                  autofillHints: const [AutofillHints.email],
                  enabled: !saving,
                  decoration: InputDecoration(labelText: c.t('電子郵件', 'Email')),
                  onSubmitted: (_) => _submit(),
                ),
                const SizedBox(height: 16),
                FilledButton(onPressed: saving ? null : _submit, child: Text(c.t('寄送驗證碼', 'Send code'))),
              ],
            ],
            if (loaded && (otp || step == _Step.recovery)) ...[
              Text(
                otp
                    ? c.t('請輸入寄到 ${_email.text} 的驗證碼。', 'Enter the code sent to ${_email.text}.')
                    : c.t('輸入建立帳號時儲存的復原碼。', 'Enter the recovery code you saved at registration.'),
              ),
              const SizedBox(height: 20),
              TextField(
                controller: _secret,
                enabled: !saving,
                obscureText: !visible,
                enableSuggestions: false,
                autocorrect: false,
                autofillHints: otp ? const [AutofillHints.oneTimeCode] : const [AutofillHints.password],
                keyboardType: otp ? TextInputType.number : TextInputType.visiblePassword,
                inputFormatters: otp
                    ? [FilteringTextInputFormatter.digitsOnly, LengthLimitingTextInputFormatter(6)]
                    : [],
                decoration: InputDecoration(
                  labelText: otp ? c.t('驗證碼', 'Verification code') : c.t('復原碼', 'Recovery code'),
                  suffixIcon: _visibility(c),
                ),
                onSubmitted: (_) => _submit(),
              ),
              const SizedBox(height: 16),
              FilledButton(
                onPressed: saving ? null : _submit,
                child: Text(deleting ? c.t('確認刪除', 'Review deletion') : c.t('登入', 'Sign in')),
              ),
              if (otp)
                TextButton(
                  onPressed: saving ? null : () => _step(_Step.email),
                  child: Text(c.t('返回信箱設定，重新申請驗證碼', 'Return to email to request a new code')),
                ),
              if (otp)
                TextButton(
                  onPressed: saving ? null : () => _step(_Step.email),
                  child: Text(c.t('重新寄送或修改信箱', 'Resend or edit email')),
                ),
            ],
            if (save) ...[
              Notice(
                c.t(
                  '這組復原碼只會顯示一次，是你登入與刪除帳號的唯一憑證。任何拿到它的人都能登入，請勿分享。',
                  'This code appears only once. It is your only way to sign in or delete this account. Anyone with it can sign in. Keep it private.',
                ),
                urgent: true,
              ),
              Panel(
                children: [
                  Row(
                    children: [
                      Expanded(child: Text(c.t('帳號復原碼', 'Recovery code'), style: c.text.titleMedium)),
                      _visibility(c),
                    ],
                  ),
                  if (visible)
                    SelectableText(
                      registration!['recovery'] as String,
                      style: const TextStyle(fontSize: 18, fontFamily: 'monospace', height: 1.6),
                    )
                  else
                    const Text('••••••••••••••••••••'),
                ],
              ),
              CheckboxListTile(
                value: saved,
                contentPadding: EdgeInsets.zero,
                onChanged: saving || !visible && !saved ? null : (value) => setState(() => saved = value!),
                title: Text(c.t('我已將復原碼存進密碼管理工具。', 'I saved this code in my password manager.')),
              ),
              FilledButton(
                onPressed: saving || !saved ? null : _submit,
                child: Text(c.t('開始使用', 'Continue')),
              ),
              TextButton(
                onPressed: saving
                    ? null
                    : () async {
                        if (await confirm(
                              c,
                              c.t('離開前請儲存復原碼', 'Save your code before leaving'),
                              c.t('離開後無法再次查看復原碼。', 'You cannot view this recovery code again.'),
                              c.t('離開', 'Leave'),
                            ) &&
                            c.mounted) {
                          Navigator.of(c).pop();
                        }
                      },
                child: Text(c.t('稍後登入', 'Sign in later')),
              ),
            ],
            if (problem != null) Notice(c.message(problem), urgent: true),
            if (saving && ModalRoute.of(c)?.isCurrent == true)
              const Padding(
                padding: EdgeInsets.all(20),
                child: Center(child: CircularProgressIndicator.adaptive()),
              ),
            if (reset)
              TextButton(
                onPressed: saving ? null : () => _step(_Step.choose),
                child: Text(c.t('其他登入方式', 'Other sign-in options')),
              ),
            const SizedBox(height: 20),
            Policies(deletion: deleting),
          ],
        ),
      ),
    );
  }

  Widget _visibility(BuildContext c) => IconButton(
    tooltip: visible ? c.t('隱藏', 'Hide') : c.t('顯示', 'Show'),
    onPressed: () => setState(() => visible = !visible),
    icon: Icon(visible ? Icons.visibility_off_outlined : Icons.visibility_outlined),
  );
}
