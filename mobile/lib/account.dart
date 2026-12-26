import 'dart:io';
import 'package:flutter/material.dart';
import 'access.dart';
import 'billing.dart';
import 'common.dart';
import 'session.dart';

class AccountPage extends StatelessWidget {
  final Session session;
  const AccountPage(this.session, {super.key});
  @override
  Widget build(BuildContext c) {
    final s = session, a = s.account;
    final id = a?.id ?? '';
    return PageBody(
      refresh: s.refresh,
      children: [
        Text(c.t('帳號與方案', 'Account & plan'), style: c.text.headlineMedium),
        const SizedBox(height: 20),
        if (s.demo) ...[
          Panel(
            children: [
              Text(c.t('離線示範', 'Offline demo'), style: c.text.titleLarge),
              const SizedBox(height: 8),
              Text(
                c.t(
                  '這些範例資料只留在記憶體，包含示範用的 Pro 控制項。結束後不會保留，也不會使用 AI 額度。',
                  'Sample desktops and Pro controls run locally. Nothing is saved or billed.',
                ),
              ),
              const SizedBox(height: 20),
              FilledButton(onPressed: () => s.end(), child: Text(c.t('返回首頁', 'Back to start'))),
            ],
          ),
        ] else ...[
          if (a != null) ...[
            Panel(
              children: [
                Text(a.email ?? '#${id.substring(0, id.length.clamp(0, 8))}', style: c.text.titleMedium),
                const SizedBox(height: 10),
                Text(a.entitled ? 'Aixlarity Pro' : c.t('免費方案', 'Free plan'), style: c.text.headlineSmall),
                const SizedBox(height: 6),
                Text(
                  c.t(
                    '已連結 ${s.devices.length} / ${a.limit} 台電腦',
                    '${s.devices.length} of ${a.limit} desktops linked',
                  ),
                ),
                if (a.entitled)
                  Text(
                    c.t('有效期限  ${_expiry(c, a.expiresAt!)}', 'Active through ${_expiry(c, a.expiresAt!)}'),
                  ),
              ],
            ),
            const SizedBox(height: 16),
            if (s.billingEnabled || a.entitled) ...[
              Panel(
                children: [
                  Text('Aixlarity Pro', style: c.text.titleLarge),
                  const SizedBox(height: 8),
                  Text(
                    c.t(
                      '免費版可連結一台電腦，查看進度並暫停工作。Pro 最多可連結五台，能讓代理做完手邊的工作再停，也能在電腦授權後遠端繼續。',
                      'Free lets you monitor and pause one desktop. Pro supports five, lets agents finish current work before stopping, and can resume goals with desktop permission.',
                    ),
                  ),
                  const SizedBox(height: 10),
                  Text(
                    c.t('訂閱不含任何 AI 方案或模型額度。', 'AI plans and model usage are billed separately.'),
                    style: c.text.bodyMedium,
                  ),
                  if (s.billing case final store?)
                    _Plans(store, subscribed: a.entitled)
                  else if (!a.entitled)
                    Notice(
                      c.t(
                        '目前未開放訂閱。免費功能仍可使用。',
                        'Subscriptions are unavailable. You can keep using the free plan.',
                      ),
                    ),
                  if (a.entitled || s.billing != null)
                    TextButton(
                      onPressed: () => external(
                        c,
                        Platform.isIOS
                            ? 'https://apps.apple.com/account/subscriptions'
                            : 'https://play.google.com/store/account/subscriptions',
                      ),
                      child: Text(c.t('管理或取消訂閱', 'Manage or cancel subscription')),
                    ),
                ],
              ),
              const SizedBox(height: 16),
            ],
          ],
          OutlinedButton(
            onPressed: s.busy
                ? null
                : () async {
                    if (await confirm(
                          c,
                          c.t('登出這支手機？', 'Sign out on this phone?'),
                          c.t(
                            '請先確認已保存復原碼，或可使用註冊信箱。',
                            'Make sure you have your recovery code or access to your email.',
                          ),
                          c.t('登出', 'Sign out'),
                        ) &&
                        c.mounted) {
                      await s.end();
                    }
                  },
            child: Text(c.t('登出', 'Sign out')),
          ),
          if (a != null)
            TextButton(
              onPressed: s.busy
                  ? null
                  : () => Navigator.of(
                      c,
                    ).push(MaterialPageRoute(builder: (_) => AccessPage(s, deleting: true))),
              child: Text(c.t('刪除帳號', 'Delete account'), style: TextStyle(color: c.colors.error)),
            ),
        ],
        const SizedBox(height: 14),
        const Policies(deletion: true),
      ],
    );
  }

  String _expiry(BuildContext c, int seconds) =>
      MaterialLocalizations.of(c).formatMediumDate(DateTime.fromMillisecondsSinceEpoch(seconds * 1000));
}

class _Plans extends StatelessWidget {
  final Billing store;
  final bool subscribed;
  const _Plans(this.store, {required this.subscribed});
  @override
  Widget build(BuildContext c) => ListenableBuilder(
    listenable: store,
    builder: (c, _) => Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SizedBox(height: 12),
        if (!subscribed && store.products.isEmpty)
          FilledButton(
            onPressed: store.busy ? null : store.load,
            child: Text(c.t('查看商店價格', 'See store prices')),
          ),
        if (!subscribed && store.products.isNotEmpty) ...[
          Text(
            c.t(
              '方案會自動續訂。如不想續訂，請在本期結束至少 24 小時前到商店取消。',
              'Subscriptions renew automatically. Cancel in your store at least 24 hours before the period ends to avoid renewal.',
            ),
          ),
          for (final sku in [monthly, yearly])
            if (store.products[sku] case final plan?)
              Padding(
                padding: const EdgeInsets.only(top: 10),
                child: FilledButton(
                  onPressed: store.busy ? null : () => store.purchase(plan),
                  child: Text(
                    sku == monthly
                        ? c.t('每月訂閱  ${plan.price}', 'Subscribe · ${plan.price} / month')
                        : c.t('每年訂閱  ${plan.price}', 'Subscribe · ${plan.price} / year'),
                  ),
                ),
              ),
        ],
        if (store.busy) const Padding(padding: EdgeInsets.all(12), child: LinearProgressIndicator()),
        if (store.message != null) Notice(c.message(store.message)),
        TextButton(
          onPressed: store.busy
              ? null
              : () async {
                  if (!store.available) await store.load();
                  if (c.mounted) await store.purchase(null);
                },
          child: Text(c.t('回復購買項目', 'Restore purchases')),
        ),
      ],
    ),
  );
}
