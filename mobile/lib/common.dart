import 'package:flutter/material.dart';
import 'package:url_launcher/url_launcher.dart';

import 'model.dart';

const ink = Color(0xff0b1825);
const mint = Color(0xff58e5ce);
const teal = Color(0xff006d60);
const amber = Color(0xffffbf58);

extension Words on BuildContext {
  String t(String zh, String en) => Localizations.localeOf(this).languageCode == 'zh' ? zh : en;
  // Keep the offer people see before creating an account identical to the welcome screen.
  String get planSummary => t(
    '免費連結一台電腦，查看連線狀態和整合進度。詳細狀態與遠端操作需訂閱 Pro。',
    'Check connectivity and progress on one desktop for free. Details and remote controls require Pro.',
  );
  TextTheme get text => Theme.of(this).textTheme;
  ColorScheme get colors => Theme.of(this).colorScheme;
  Color get subtle => colors.onSurfaceVariant;
  String action(String key) => switch (key) {
    'pause' => t('暫停', 'Pause'),
    'resume' => t('繼續執行', 'Resume'),
    'drain' => t('做完手邊工作再停', 'Finish current work'),
    'unlink' => t('解除連結', 'Unlink'),
    _ => t('操作', 'Action'),
  };
  String state(String key) => switch (key) {
    'draft' => t('草稿', 'Draft'),
    'planning' => t('規劃中', 'Planning'),
    'running' => t('執行中', 'Running'),
    'finishing' => t('收尾中', 'Finishing'),
    'stopping' => t('正在停止', 'Stopping'),
    'needs_you' => t('等你處理', 'Needs you'),
    'interrupted' => t('執行中斷', 'Interrupted'),
    'paused' => t('已暫停', 'Paused'),
    'stopped' => t('已停止', 'Stopped'),
    'finished' => t('已全部整合，待套用', 'Integrated, awaiting acceptance'),
    'accepted' => t('已套用到專案', 'Applied to project'),
    _ => t('等候同步', 'Awaiting update'),
  };
  String message(String? code) => switch (code) {
    'invalid_code' => t(
      '驗證碼無效。請確認信中的 6 位數驗證碼，或重新申請。',
      'Check the six digits in your email or request a new code.',
    ),
    'invalid_recovery' => t(
      '復原碼無效。請輸入建立帳號時儲存的完整復原碼，包含英文大小寫。復原碼無法補發。',
      'Enter the complete recovery code saved at registration. It is case-sensitive and cannot be reissued.',
    ),
    'invalid_email' => t('請填寫有效的電子郵件地址。', 'Enter a valid email address.'),
    'unknown_delivery' => t(
      '沒有收到回覆。先到電腦確認，以免重複交辦。',
      'No receipt yet. Check the desktop before sending again.',
    ),
    'request_size' => t('請輸入需求，最多 4,095 個 UTF-8 位元組。', 'Enter a request up to 4,095 UTF-8 bytes.'),
    'project_pair' => t('請在這支手機重新配對，並允許交辦。', 'Pair again on this phone with Allow requests.'),
    'pro_required' => t('這項操作需要有效的 Pro 訂閱。', 'An active Pro subscription is required.'),
    'device_limit' => t('已達連結上限，請先解除其他連結。', 'Unlink another desktop to make room.'),
    'offline' => t('裝置離線，請先檢查連線。', 'This device is offline. Check its connection.'),
    'stale' || 'invalid_state' => t('進度已變更。請重新整理後再操作。', 'Things have changed. Refresh and try again.'),
    'rate_limited' => t('操作次數過多，請稍後再試。', 'Too many attempts. Please try again later.'),
    'unauthorized' => t('登入已逾時，請重新登入。', 'Your session expired. Sign in again.'),
    'storage' => t(
      '無法存取裝置的安全儲存空間。請解鎖後再試。',
      'Secure storage is unavailable. Unlock your phone and try again.',
    ),
    'local_logout' => t(
      '已從這支手機登出，但伺服器未確認撤銷登入。',
      'Signed out on this phone. The server could not confirm revocation.',
    ),
    'applied' => t('已執行', 'Applied'),
    'pending' => t('等待確認', 'Pending confirmation'),
    'expired' => t('已逾時，請重新整理後再試。', 'Expired. Refresh before retrying.'),
    'failed' || 'denied' => t('電腦未執行這項操作。請到電腦查看。', 'The desktop did not apply this action. Check it there.'),
    'verified' => t('訂閱已驗證，Pro 已啟用。', 'Subscription verified. Pro is active.'),
    'restoring' => t('正在向商店查詢…', 'Checking the store…'),
    'checking_plan' => t('正在確認訂閱狀態…', 'Checking your subscription…'),
    'already_active' => t('這個帳號已有 Pro 訂閱，無須再購買。', 'Pro is already active. No new purchase is needed.'),
    'nothing_to_restore' => t('商店查無可回復的訂閱。', 'No current subscription was found in this store.'),
    'price_changed' => t('售價已更新，請確認新價格再訂閱。', 'Prices changed. Review the updated price before subscribing.'),
    'payment_pending' => t(
      '商店尚未確認付款。請勿重複購買，付款完成後可回復購買項目。',
      'Payment is pending. Avoid buying again. You can restore once payment is complete.',
    ),
    'check_again' => t(
      '尚未收到商店確認。請先到商店查看訂閱，再回復購買項目，以免重複扣款。',
      'Waiting for store confirmation. Check your subscriptions and restore to avoid paying twice.',
    ),
    'cancelled' => t('已取消購買。', 'Purchase cancelled.'),
    'store_failed' => t('商店目前無法提供方案，請稍後再試。', 'Store plans are unavailable. Please try again later.'),
    'wrong_account' => t(
      '這筆訂閱屬於其他 Aixlarity 帳號，請登入原帳號回復購買項目。',
      'This subscription belongs to another Aixlarity account. Sign in to the original account to restore it.',
    ),
    'unverified' => t('尚未驗證訂閱，請使用原帳號回復購買。', 'Purchase not verified. Restore using the original account.'),
    _ => t('暫時無法連線。請稍後再試。', 'Could not connect. Please try again.'),
  };
}

String issue(Object error) => error is Failure ? error.code : 'unavailable';

void notify(BuildContext c, String text) {
  ScaffoldMessenger.of(c)
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(text)));
}

Future<bool> confirm(
  BuildContext c,
  String title,
  String body,
  String action, {
  bool destructive = false,
}) async {
  return await showDialog<bool>(
        context: c,
        builder: (ctx) => AlertDialog.adaptive(
          title: Text(title),
          content: Text(body),
          actions: [
            TextButton(onPressed: () => Navigator.pop(ctx, false), child: Text(c.t('取消', 'Cancel'))),
            TextButton(
              onPressed: () => Navigator.pop(ctx, true),
              child: Text(action, style: destructive ? TextStyle(color: c.colors.error) : null),
            ),
          ],
        ),
      ) ??
      false;
}

Future<void> external(BuildContext c, String url) async {
  try {
    if (await launchUrl(Uri.parse(url), mode: LaunchMode.externalApplication)) return;
  } catch (_) {
    /* Never surface native errors in a toast. */
  }
  if (c.mounted) notify(c, c.t('無法開啟連結。', 'Unable to open this link.'));
}

class Policies extends StatelessWidget {
  const Policies({super.key, this.deletion = false, this.terms = true, this.appleEula = false});
  final bool deletion, terms, appleEula;
  @override
  Widget build(BuildContext c) => Wrap(
    alignment: WrapAlignment.center,
    children: [
      for (final link in <String, String>{
        if (terms) 'privacy': c.t('隱私權政策', 'Privacy Policy'),
        if (terms) 'terms': c.t('服務條款', 'Terms'),
        if (deletion) 'delete': c.t('刪除帳號說明', 'Account deletion'),
      }.entries)
        TextButton(
          onPressed: () => external(c, 'https://mobile.aixlarity.com/${link.key}'),
          child: Text(link.value),
        ),
      if (appleEula)
        TextButton(
          onPressed: () => external(c, 'https://www.apple.com/legal/internet-services/itunes/dev/stdeula/'),
          child: Text(c.t('Apple 標準授權合約（EULA）', 'Apple Standard EULA')),
        ),
    ],
  );
}

class Panel extends StatelessWidget {
  final List<Widget> children;
  const Panel({super.key, required this.children});
  @override
  Widget build(BuildContext c) => Container(
    padding: const EdgeInsets.all(18),
    decoration: BoxDecoration(
      color: c.colors.surface,
      borderRadius: BorderRadius.circular(22),
      border: Border.all(color: c.colors.outlineVariant),
    ),
    child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: children),
  );
}

class Tag extends StatelessWidget {
  final String text;
  final Color shade;
  final Color fg;
  const Tag(this.text, {super.key, this.shade = const Color(0x2225d4b1), this.fg = mint});
  @override
  Widget build(BuildContext c) => Container(
    padding: const EdgeInsets.symmetric(vertical: 5, horizontal: 11),
    decoration: BoxDecoration(color: shade, borderRadius: BorderRadius.circular(30)),
    child: Text(
      text,
      style: TextStyle(fontWeight: FontWeight.w700, color: fg, fontSize: 13),
    ),
  );
}

class PageBody extends StatelessWidget {
  final List<Widget> children;
  final Future<void> Function()? refresh;
  const PageBody({super.key, required this.children, this.refresh});
  @override
  Widget build(BuildContext c) {
    final body = ListView(
      padding: const EdgeInsets.fromLTRB(18, 12, 18, 28),
      physics: const AlwaysScrollableScrollPhysics(),
      keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
      // The dashboard is bounded to five links. Keep the device controls
      // and the expanded dispatch details alive while the composer grows.
      children: refresh == null
          ? children
          : [Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: children)],
    );
    return SafeArea(
      top: false,
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 660),
          child: refresh == null ? body : RefreshIndicator.adaptive(onRefresh: refresh!, child: body),
        ),
      ),
    );
  }
}

class Notice extends StatelessWidget {
  final String text;
  final bool urgent;
  const Notice(this.text, {super.key, this.urgent = false});
  @override
  Widget build(BuildContext c) => Semantics(
    liveRegion: true,
    child: Container(
      margin: const EdgeInsets.symmetric(vertical: 10),
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: urgent ? const Color(0xffffe9c3) : c.colors.primaryContainer,
        borderRadius: BorderRadius.circular(14),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(
            urgent ? Icons.notification_important_outlined : Icons.info_outline,
            size: 21,
            color: urgent ? ink : c.colors.onPrimaryContainer,
          ),
          const SizedBox(width: 10),
          Expanded(
            child: Text(
              text,
              style: TextStyle(height: 1.4, color: urgent ? ink : c.colors.onPrimaryContainer),
            ),
          ),
        ],
      ),
    ),
  );
}
