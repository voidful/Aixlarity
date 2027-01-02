import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'common.dart';
import 'envelope.dart';
import 'model.dart';
import 'request_draft.dart';

// The fixed composer and sheet follow the thumb-reachable editing patterns
// of ChatGPT, Claude and Gemini mobile. The device and receipt belong to the
// project link, so they stay visible even with the keyboard on screen.
class GoalComposer extends StatelessWidget {
  final double availableHeight;
  const GoalComposer(
    this.draft, {
    super.key,
    required this.openLinks,
    required this.demo,
    required this.availableHeight,
  });
  final RequestDraft draft;
  final VoidCallback openLinks, demo;

  Future<void> _choose(BuildContext context) async {
    draft.focus.unfocus();
    final target = await showModalBottomSheet<Device>(
      showDragHandle: true,
      isScrollControlled: true,
      useSafeArea: true,
      context: context,
      builder: (c) => SafeArea(
        child: ListenableBuilder(
          listenable: draft,
          builder: (c, _) => SingleChildScrollView(
            padding: const EdgeInsets.fromLTRB(18, 0, 18, 18),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(c.t('交給哪台電腦？', 'Which desktop?'), style: c.text.titleLarge),
                const SizedBox(height: 12),
                Text(
                  c.t(
                    '每個連結只授權一個專案。只用用戶端額度或本機模型，套用變更前仍要你在電腦確認。',
                    'Each link authorizes one project. Only client quota or local models are used. Apply changes on the desktop.',
                  ),
                ),
                const SizedBox(height: 10),
                for (final device in draft.links)
                  ListTile(
                    leading: const Icon(Icons.desktop_windows_outlined),
                    title: Text(device.linkName),
                    subtitle: Text(
                      !device.online
                          ? c.t('離線', 'Offline')
                          : device.available
                          ? c.t('可以交辦', 'Ready')
                          : c.t('先到電腦處理目前的目標', 'Check the current goal on your desktop'),
                    ),
                    trailing: device.id == draft.selected?.id ? const Icon(Icons.check_rounded) : null,
                    onTap: () => Navigator.pop(c, device),
                  ),
                if (draft.links.isEmpty) Text(c.t('配對時請開啟「允許交辦」。', 'Turn on Allow requests while pairing.')),
                const SizedBox(height: 16),
                OutlinedButton.icon(
                  onPressed: () {
                    Navigator.pop(c);
                    openLinks();
                  },
                  icon: const Icon(Icons.link_rounded),
                  label: Text(c.t('管理連結', 'Manage links')),
                ),
              ],
            ),
          ),
        ),
      ),
    );
    if (context.mounted && target != null) draft.select(target);
  }

  Widget _demoButton(BuildContext c, VoidCallback tap) => OutlinedButton.icon(
    onPressed: tap,
    icon: const Icon(Icons.play_circle_outline_rounded, size: 19),
    label: Text(c.t('離線試用，不用登入', 'Try demo without signing in'), textAlign: TextAlign.center),
    style: OutlinedButton.styleFrom(
      minimumSize: const Size(44, 48),
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
    ),
  );

  Future<void> _preview(BuildContext context) async {
    draft.focus.unfocus();
    final review = draft.review || draft.mustReview;
    await showModalBottomSheet<void>(
      showDragHandle: true,
      isScrollControlled: true,
      useSafeArea: true,
      context: context,
      builder: (c) => SafeArea(
        child: SingleChildScrollView(
          padding: const EdgeInsets.fromLTRB(22, 0, 22, 24),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(c.t('交辦預覽', 'Request preview'), style: c.text.headlineSmall),
              const SizedBox(height: 6),
              Text(
                c.t('離線示範，未送出需求，也未使用 AI 額度。', 'Offline preview. Nothing sent and no AI usage.'),
                style: c.text.bodyMedium?.copyWith(color: c.colors.primary),
              ),
              const SizedBox(height: 18),
              Container(
                padding: const EdgeInsets.all(14),
                decoration: BoxDecoration(
                  color: c.colors.primary.withValues(alpha: .07),
                  borderRadius: BorderRadius.circular(18),
                ),
                child: Text(
                  draft.editor.text.trim(),
                  maxLines: 5,
                  overflow: TextOverflow.ellipsis,
                  style: c.text.bodyLarge,
                ),
              ),
              const SizedBox(height: 10),
              for (final (icon, title, detail) in [
                (
                  Icons.computer_rounded,
                  c.t('檢查電腦與額度', 'Check the desktop'),
                  c.t('確認可用工具、剩餘額度和磁碟空間。', 'Look for available tools, quota and disk space.'),
                ),
                (
                  Icons.account_tree_outlined,
                  review ? c.t('先給你看計畫', 'Review first') : c.t('自動分工', 'Assign work'),
                  review
                      ? c.t('等你在電腦確認後才開始。', 'Work waits for your approval on the desktop.')
                      : c.t('一位代理規劃，各自獨立的任務可同時執行。', 'One agent plans. Independent tickets can run together.'),
                ),
                (
                  Icons.verified_outlined,
                  c.t('由你驗收', 'You decide'),
                  c.t('在副本驗證，回到電腦決定是否套用。', 'Verify in a copy. Apply the result on your desktop.'),
                ),
              ])
                ListTile(
                  contentPadding: EdgeInsets.zero,
                  leading: Icon(icon, color: c.colors.primary),
                  title: Text(title),
                  subtitle: Text(detail),
                ),
              const SizedBox(height: 14),
              Text(c.t('實際交辦需要 Pro，並在電腦授權專案。', 'Sending a request requires Pro and desktop authorization.')),
              const SizedBox(height: 16),
              FilledButton(onPressed: () => Navigator.pop(c), child: Text(c.t('繼續編輯', 'Keep editing'))),
              if (!draft.session.signedIn) ...[
                const SizedBox(height: 8),
                _demoButton(c, () {
                  Navigator.pop(c);
                  demo();
                }),
              ],
            ],
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext c) => ListenableBuilder(
    listenable: Listenable.merge([draft, draft.focus]),
    builder: (c, _) {
      final s = draft.session;
      final device = draft.selected;
      final preview = draft.preview;
      final compact =
          s.signedIn &&
          !draft.focus.hasFocus &&
          draft.editor.text.isEmpty &&
          !draft.pending &&
          !draft.sending &&
          (draft.message == null || draft.message == 'created') &&
          (device?.available != true || device?.goal?.total != 0);
      final busy = draft.sending || draft.pending;
      final useReview = draft.mustReview || draft.review;
      final value = draft.editor.value, bytes = requestBytes(value.text);
      final over = bytes > requestLimit;
      final suggestDemo = !s.signedIn && !s.demo && bytes == 0 && !draft.focus.hasFocus;
      final compressed = availableHeight < 365;
      // A landscape keyboard can leave just two lines above the controls.
      // Keep multiline editing, including pastes, even when only one fits.
      final tight = availableHeight < 215;
      final canSend = !s.busy && device?.available == true && s.fresh && !preview;
      final disabled = bytes == 0 || over || busy || (!preview && !canSend);
      void submit({required bool tap}) {
        if (disabled || draft.editor.value != value) return;
        // Android IMEs often keep even the final English word underlined.
        // A deliberate tap commits exactly the text shown. A keyboard
        // shortcut must never consume a candidate-selection keystroke.
        if (value.composing.isValid && !value.composing.isCollapsed) {
          if (!tap) return;
          draft.editor.clearComposing();
        }
        if (preview) {
          _preview(c);
        } else {
          draft.submit(device!);
        }
      }

      final action = preview
          ? c.t('預覽', 'Preview')
          : useReview
          ? c.t('規劃', 'Plan')
          : c.t('交辦', 'Send');
      final label = device == null ? c.t('選擇電腦', 'Choose desktop') : device.linkName;
      final hint = over
          ? c.t(
              '超出 ${bytes - requestLimit} 個位元組，請縮短需求。',
              '${bytes - requestLimit} bytes over the limit. Shorten the request.',
            )
          : draft.sending && !draft.pending
          ? c.t('正在加密…', 'Encrypting…')
          : busy
          ? c.t('已加密，等候電腦接收…', 'Encrypted. Waiting for desktop…')
          : draft.message == 'created'
          ? c.t('電腦已建立目標，可查看進度。', 'Goal created. Follow progress above.')
          : draft.message != null
          ? c.message(draft.message)
          : preview
          ? (!s.signedIn && !draft.focus.hasFocus && !compressed
                ? c.t('先試寫需求，只在這支手機預覽。', 'Draft here. Preview stays on this phone.')
                : null)
          : device == null
          ? draft.links.isEmpty
                ? c.t('連結電腦時開啟「允許交辦」。', 'Enable Allow requests while pairing.')
                : c.t('請指定要交辦的電腦。', 'Choose a desktop before sending.')
          : !s.fresh || !device.online
          ? c.t('電腦離線。草稿留在這裡。', 'Offline. Your draft stays here.')
          : device.inbox?.result == 'pending'
          ? c.t('等候電腦接收上一筆需求。', 'Waiting for the previous request.')
          : !device.available
          ? c.t('請先在電腦處理目前的目標。', 'Finish the current goal on the desktop first.')
          : c.t('只用用戶端額度或本機模型，由你套用。', 'Client quota or local model. You apply changes.');
      final color = over || (draft.message != null && draft.message != 'created')
          ? c.colors.error
          : c.colors.primary;
      return SizedBox(
        width: double.infinity,
        child: Center(
          heightFactor: 1,
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 660),
            child: Padding(
              padding: EdgeInsets.fromLTRB(14, compressed ? 2 : 6, 14, compressed ? 3 : 10),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (hint != null && (!compact || draft.message == 'created'))
                    Semantics(
                      liveRegion: true,
                      child: Padding(
                        padding: const EdgeInsets.fromLTRB(7, 0, 4, 5),
                        child: Row(
                          children: [
                            if (busy)
                              Icon(Icons.schedule_rounded, color: color, size: 17)
                            else
                              Icon(
                                draft.message == 'created'
                                    ? Icons.check_circle_outline
                                    : over || draft.message != null
                                    ? Icons.info_outline_rounded
                                    : Icons.lock_outline_rounded,
                                color: color,
                                size: 16,
                              ),
                            const SizedBox(width: 6),
                            Expanded(
                              child: Text(
                                hint,
                                style: c.text.bodySmall?.copyWith(color: color, height: 1.35),
                              ),
                            ),
                            if (draft.message != null && !over)
                              IconButton(
                                tooltip: c.t('關閉提示', 'Dismiss'),
                                onPressed: draft.dismiss,
                                icon: const Icon(Icons.close_rounded, size: 18),
                              ),
                          ],
                        ),
                      ),
                    ),
                  DecoratedBox(
                    decoration: BoxDecoration(
                      color: c.colors.surface,
                      borderRadius: BorderRadius.circular(25),
                      border: Border.all(color: over ? c.colors.error : c.colors.outlineVariant),
                      boxShadow: [
                        BoxShadow(
                          color: ink.withValues(alpha: .065),
                          blurRadius: 18,
                          offset: const Offset(0, 3),
                        ),
                      ],
                    ),
                    child: Padding(
                      padding: const EdgeInsets.fromLTRB(8, 3, 8, 7),
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          if (!preview && !compact)
                            Align(
                              alignment: Alignment.centerLeft,
                              child: TextButton(
                                onPressed: busy ? null : () => _choose(c),
                                child: Row(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    const Icon(Icons.desktop_windows_outlined, size: 17),
                                    const SizedBox(width: 7),
                                    Flexible(
                                      child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis),
                                    ),
                                    const Icon(Icons.keyboard_arrow_down_rounded, size: 18),
                                  ],
                                ),
                              ),
                            ),
                          CallbackShortcuts(
                            key: const ValueKey('editor-shortcuts'),
                            bindings: {
                              for (final key in [
                                const SingleActivator(LogicalKeyboardKey.enter, meta: true),
                                const SingleActivator(LogicalKeyboardKey.enter, control: true),
                              ])
                                key: () => submit(tap: false),
                            },
                            child: TextField(
                              key: const Key('goal-input'),
                              controller: draft.editor,
                              focusNode: draft.focus,
                              minLines: compressed || compact ? 1 : 2,
                              maxLines: compressed
                                  ? 2
                                  : availableHeight < 500
                                  ? 4
                                  : 5,
                              keyboardType: TextInputType.multiline,
                              textInputAction: TextInputAction.newline,
                              style: c.text.bodyLarge?.copyWith(fontSize: 17, height: 1.35),
                              textCapitalization: TextCapitalization.sentences,
                              enableIMEPersonalizedLearning: false,
                              decoration: InputDecoration(
                                filled: false,
                                isDense: true,
                                border: InputBorder.none,
                                contentPadding: tight
                                    ? const EdgeInsets.symmetric(horizontal: 10, vertical: 3)
                                    : const EdgeInsets.fromLTRB(10, 12, 10, 10),
                                hintText: compact
                                    ? c.t('起草新需求…', 'Draft a request…')
                                    : c.t('想交給代理做什麼？', 'What should the agents do?'),
                                hintMaxLines: 2,
                              ),
                            ),
                          ),
                          if (suggestDemo)
                            _demoButton(c, demo)
                          else if (!compact)
                            Row(
                              children: [
                                Expanded(
                                  child: Align(
                                    alignment: Alignment.centerLeft,
                                    child: TextButton(
                                      key: const Key('review-first'),
                                      style: TextButton.styleFrom(
                                        foregroundColor: useReview ? c.colors.primary : c.subtle,
                                        backgroundColor: useReview
                                            ? c.colors.primary.withValues(alpha: .09)
                                            : null,
                                        padding: const EdgeInsets.symmetric(horizontal: 10),
                                        minimumSize: const Size(44, 44),
                                      ),
                                      onPressed: busy
                                          ? null
                                          : () => draft.mustReview
                                                ? notify(
                                                    c,
                                                    c.t(
                                                      '需求裡已指定先看計畫。',
                                                      'Your request specifies planning only.',
                                                    ),
                                                  )
                                                : draft.toggle(),
                                      child: Semantics(
                                        toggled: useReview,
                                        child: Row(
                                          mainAxisSize: MainAxisSize.min,
                                          children: [
                                            Icon(
                                              useReview
                                                  ? Icons.check_circle_rounded
                                                  : Icons.pending_actions_rounded,
                                              size: 19,
                                            ),
                                            const SizedBox(width: 6),
                                            Flexible(child: Text(c.t('先看計畫', 'Plan first'))),
                                          ],
                                        ),
                                      ),
                                    ),
                                  ),
                                ),
                                if (bytes > requestLimit * .8 &&
                                    MediaQuery.sizeOf(c).width >= 370 &&
                                    MediaQuery.textScalerOf(c).scale(12) < 16)
                                  Padding(
                                    padding: const EdgeInsets.only(right: 6),
                                    child: Text('$bytes/$requestLimit', style: c.text.labelSmall),
                                  ),
                                FilledButton(
                                  key: const Key('goal-submit'),
                                  style: FilledButton.styleFrom(
                                    minimumSize: const Size(48, 46),
                                    padding: const EdgeInsets.symmetric(horizontal: 14),
                                    shape: const StadiumBorder(),
                                  ),
                                  onPressed: disabled ? null : () => submit(tap: true),
                                  child: Row(
                                    mainAxisSize: MainAxisSize.min,
                                    children: [
                                      Text(action),
                                      const SizedBox(width: 5),
                                      Icon(
                                        preview ? Icons.arrow_forward_rounded : Icons.arrow_upward_rounded,
                                        size: 19,
                                      ),
                                    ],
                                  ),
                                ),
                              ],
                            ),
                        ],
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      );
    },
  );
}
