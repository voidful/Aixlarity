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
    final showPro = !s.demo && a != null && (s.billingEnabled || a.entitled);
    final apple = s.storefront.apple;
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
                    '已連結 ${s.devices.length} 台電腦，目前方案可查看 ${a.limit} 台。',
                    '${s.devices.length} linked · Your plan covers ${a.limit}',
                  ),
                ),
                if (a.entitled)
                  Text(
                    c.t('有效期限  ${_expiry(c, a.expiresAt!)}', 'Active through ${_expiry(c, a.expiresAt!)}'),
                  ),
              ],
            ),
            const SizedBox(height: 16),
            if (showPro) ...[
              Panel(
                children: [
                  Text('Aixlarity Pro', style: c.text.titleLarge),
                  const SizedBox(height: 8),
                  Text(
                    c.t(
                      '免費版可連結一台電腦，查看連線狀態和整合進度。Pro 最多可連結五台，查看工單狀態、派工預覽與預算，並可遠端暫停、收尾，或在電腦授權後繼續執行。',
                      'Free shows connectivity and progress on one desktop. Pro supports up to five, adds ticket status, dispatch and budgets, and lets you pause, finish current work or resume with desktop permission.',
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
                  if (a.entitled)
                    Text(
                      c.t(
                        '請到原訂閱商店管理或取消自動續訂。登出或刪除帳號不會取消訂閱。',
                        'Manage or cancel automatic renewal in the original store. Signing out or deleting your account does not cancel the subscription.',
                      ),
                    ),
                  if (a.entitled || s.billing != null)
                    TextButton(
                      onPressed: () => external(
                        c,
                        apple
                            ? 'https://apps.apple.com/account/subscriptions'
                            : 'https://play.google.com/store/account/subscriptions',
                      ),
                      child: Text(
                        apple
                            ? c.t('在 App Store 管理或取消訂閱', 'Manage or cancel in the App Store')
                            : c.t('在 Google Play 管理或取消訂閱', 'Manage or cancel in Google Play'),
                      ),
                    ),
                  Policies(appleEula: apple),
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
                          s.hasProjectKeys
                              ? c.t(
                                  '登出會清除草稿和這支手機上的交辦金鑰。下次交辦前須重新配對。請先確認已儲存復原碼，或可使用註冊信箱。',
                                  'Signing out clears your draft and project keys on this phone. Pair again before sending requests. Make sure you have your recovery code or access to your email.',
                                )
                              : c.t(
                                  '登出會清除草稿。請先確認已儲存復原碼，或可使用註冊信箱。',
                                  'Signing out clears your draft. Make sure you have your recovery code or access to your email.',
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
        Policies(deletion: true, terms: !showPro),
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
            onPressed: store.canPurchase ? store.load : null,
            child: Text(c.t('查看商店價格', 'See store prices')),
          ),
        if (!subscribed && store.products.isNotEmpty) ...[
          Text(
            store.shop.apple
                ? c.t(
                    '確認後由 Apple 帳號扣款，按月或按年自動續訂。若不續訂，請在本期結束至少 24 小時前到 App Store 取消。',
                    'Your Apple Account is charged at confirmation. Plans renew automatically each month or year. Cancel in the App Store at least 24 hours before the period ends to avoid renewal.',
                  )
                : c.t(
                    '確認後由 Google Play 扣款，按月或按年自動續訂。若不續訂，請在下次扣款日前到 Google Play 取消。',
                    'Google Play charges you at confirmation. Plans renew automatically each month or year. Cancel in Google Play before your next billing date to avoid renewal.',
                  ),
          ),
          for (final sku in [monthly, yearly])
            if (store.products[sku] case final plan?)
              Padding(
                padding: const EdgeInsets.only(top: 10),
                child: FilledButton(
                  onPressed: store.canPurchase ? () => store.purchase(plan) : null,
                  child: Text(
                    sku == monthly
                        ? c.t('訂閱月繳方案　每月 ${plan.price}', 'Subscribe · ${plan.price} / month')
                        : c.t('訂閱年繳方案　每年 ${plan.price}', 'Subscribe · ${plan.price} / year'),
                    textAlign: TextAlign.center,
                  ),
                ),
              ),
        ],
        if (store.busy) const Padding(padding: EdgeInsets.all(12), child: LinearProgressIndicator()),
        if (store.message != null) Notice(c.message(store.message)),
        if (!subscribed)
          Padding(
            padding: const EdgeInsets.only(top: 12),
            child: Text(
              c.t(
                '已訂閱？請用原本的 Aixlarity 帳號和商店帳號回復購買項目，以免重複付費。',
                'Already subscribed? Restore with your original Aixlarity and store accounts to avoid paying twice.',
              ),
              style: c.text.bodyMedium,
            ),
          ),
        TextButton(
          onPressed: store.busy ? null : () => store.purchase(null),
          child: Text(c.t('回復購買項目', 'Restore purchases')),
        ),
      ],
    ),
  );
}
