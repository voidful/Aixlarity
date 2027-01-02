import 'dart:async';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'common.dart';
import 'dispatch.dart';
import 'model.dart';
import 'session.dart';

Future<void> operate(BuildContext c, Session s, Device d, String action) async {
  final explanation = s.demo && action != 'unlink'
      ? c.t('只會更新離線範例，不會執行模型或產生費用。', 'Only the demo changes. No model runs or charges.')
      : switch (action) {
          'pause' => c.t('暫停這個目標，稍後可在電腦上繼續。', 'Pause this goal. You can resume it on your desktop.'),
          'drain' => c.t(
            '讓代理完成手邊的工作，期間仍可能耗用模型額度。暫時不接新任務。',
            'Let agents finish current work without starting new tickets. They may continue to use your AI quota.',
          ),
          'resume' => c.t(
            '電腦將在原本的額度限制內繼續執行。這可能使用 AI 方案額度，並產生額外費用。',
            'The desktop will resume within its existing limits. This may use your AI allowance and incur additional charges.',
          ),
          _ => c.t('移除這台電腦的連結。電腦上的工作仍會繼續。', 'Remove this link. Work will continue on the desktop.'),
        };
  if (!await confirm(c, d.linkName, explanation, c.action(action), destructive: action == 'unlink') ||
      !c.mounted) {
    return;
  }
  try {
    await s.act(d, action);
    if (!c.mounted) return;
    if (!s.demo && action != 'unlink') {
      notify(c, c.t('已送出要求，請等候電腦確認。', 'Request sent. Awaiting desktop confirmation.'));
    }
  } catch (e) {
    if (c.mounted) notify(c, c.message(issue(e)));
  }
}

class Dashboard extends StatelessWidget {
  final Session session;
  final bool links;
  final VoidCallback openLinks, openPlans;
  const Dashboard(
    this.session, {
    super.key,
    required this.links,
    required this.openLinks,
    required this.openPlans,
  });

  @override
  Widget build(BuildContext c) {
    final s = session;
    final count = s.devices.length;
    final limit = s.account?.limit ?? 1;
    final pro = s.demo || s.account?.entitled == true;
    final devices = links ? s.devices : s.devices.take(limit).where((d) => d.included).toList();
    final online = devices.where((d) => d.online).length;
    final attention = devices.where((d) => pro && d.decisions > 0);
    final requests = attention.fold(0, (total, d) => total + d.decisions);
    final awaitingAcceptance = requests > 0 && attention.every((d) => d.goal!.state == 'finished');
    final plans = attention.where((d) => d.awaitingPlanReview).length;
    return PageBody(
      refresh: s.refresh,
      children: [
        if (s.demo)
          Row(
            children: [
              Expanded(
                child: Text(
                  c.t('離線示範・不使用 AI 額度', 'Offline demo · No AI usage'),
                  style: c.text.labelLarge?.copyWith(color: c.colors.primary),
                ),
              ),
              TextButton(onPressed: s.exercise, child: Text(c.t('重設', 'Reset'))),
            ],
          ),
        Row(
          children: [
            Expanded(
              child: Text(
                links ? c.t('已連結的裝置', 'Linked desktops') : c.t('目標進度', 'Goal progress'),
                style: c.text.headlineMedium,
              ),
            ),
            if (!s.demo)
              IconButton(
                tooltip: c.t('重新整理', 'Refresh'),
                onPressed: s.refresh,
                icon: const Icon(Icons.refresh_rounded),
              ),
          ],
        ),
        const SizedBox(height: 8),
        if (s.error != null) Notice(c.message(s.error), urgent: true),
        if (!s.fresh && count > 0)
          Notice(
            c.t(
              '以下是上次同步的資料，連線恢復後才能操作。',
              'Showing the last snapshot. Controls are disabled until reconnected.',
            ),
          ),
        if (s.account == null) ...[
          if (s.error == null) const Center(child: CircularProgressIndicator.adaptive()),
        ] else if (links) ...[
          Text(
            count > limit
                ? c.t(
                    '免費版顯示最早連結的一台電腦。其餘連結仍可解除，恢復 Pro 後就能繼續查看。',
                    'Free shows the first linked desktop. You can unlink the others or restore Pro to see them again.',
                  )
                : c.t(
                    '已連結 $count 台，最多 $limit 台。每個連結一次只追蹤一個目標。',
                    'Linked $count of $limit. Each link follows one goal at a time.',
                  ),
          ),
          const SizedBox(height: 18),
          FilledButton.icon(
            onPressed: !s.fresh || count >= limit || s.busy ? null : () => _pair(c),
            icon: const Icon(Icons.add_link),
            label: Text(s.demo ? c.t('新增示範裝置', 'Add demo desktop') : c.t('連結電腦', 'Link desktop')),
          ),
          if (count >= limit) Notice(c.message('device_limit')),
          const SizedBox(height: 12),
          for (final (i, d) in devices.indexed) ...[
            Panel(
              children: [
                DeviceHeading(d, included: d.included && i < limit),
                const SizedBox(height: 14),
                if (pro && d.inbox != null)
                  Text(
                    s.hasKey(d)
                        ? c.t('這支手機可交辦新需求。', 'This phone can send requests.')
                        : c.message('project_pair'),
                  ),
                if (pro)
                  Text(
                    d.allowResume
                        ? c.t('電腦允許遠端繼續，需使用 Pro。', 'Remote resume allowed with Pro.')
                        : c.t('電腦未開放遠端繼續。', 'Remote resume is disabled on this desktop.'),
                  ),
                if (i < limit && d.lastSeen != null)
                  Text(
                    c.t('上次連線  ${_when(c, d.lastSeen!)}', 'Last seen  ${_when(c, d.lastSeen!)}'),
                    style: c.text.bodySmall,
                  ),
                const SizedBox(height: 10),
                OutlinedButton(
                  onPressed: s.busy ? null : () => operate(c, s, d, 'unlink'),
                  child: Text(c.action('unlink')),
                ),
              ],
            ),
            const SizedBox(height: 14),
          ],
          if (!s.demo)
            Text(
              c.t(
                '保持電腦開機，並讓連結程式持續執行。手機不會收到原始碼、提示詞或檔案內容。',
                'Keep your computer and the link process running. Source files, prompts and file contents stay off your phone.',
              ),
              style: c.text.bodySmall,
            ),
        ] else if (devices.isEmpty && s.fresh) ...[
          Panel(
            children: [
              Icon(Icons.devices_rounded, size: 64, color: c.colors.primary),
              const SizedBox(height: 18),
              Text(c.t('把工作帶在身邊', 'Keep your goals in view'), style: c.text.titleLarge),
              const SizedBox(height: 8),
              Text(
                pro
                    ? c.t(
                        '連結電腦上的一個目標，就能查看任務、代理狀態與用量。',
                        'Link a desktop goal to see tickets, agent activity and spending.',
                      )
                    : c.t(
                        '免費連結一台電腦，查看是否已連線，以及已整合幾項任務。',
                        'Link one desktop for free to see connectivity and how many tickets are integrated.',
                      ),
              ),
              const SizedBox(height: 20),
              FilledButton(onPressed: openLinks, child: Text(c.t('連結電腦', 'Link a desktop'))),
            ],
          ),
        ] else ...[
          Wrap(
            spacing: 12,
            runSpacing: 6,
            children: [
              Text(
                c.t('$online 台電腦已連線', online == 1 ? '1 desktop online' : '$online desktops online'),
                style: c.text.labelLarge,
              ),
              if (!s.demo && s.updated != null)
                Text(
                  c.t('${_time(c, s.updated!)} 更新', 'Updated ${_time(c, s.updated!)}'),
                  style: c.text.bodyMedium,
                ),
            ],
          ),
          if (plans > 0 && plans == requests)
            Notice(
              c.t(
                '請在電腦確認計畫，再開始執行。',
                plans == 1
                    ? 'Review the plan on your desktop to start work.'
                    : 'Review the plans on your desktop to start work.',
              ),
              urgent: true,
            )
          else if (plans > 0)
            Notice(
              c.t('有 $requests 項工作等你處理，請到電腦查看。', 'Review $requests items on your desktop.'),
              urgent: true,
            )
          else if (awaitingAcceptance)
            Notice(
              c.t('結果已備妥。請在電腦檢查變更，再決定是否套用。', 'Review the changes on your desktop before applying them.'),
              urgent: true,
            )
          else if (requests > 0)
            Notice(
              c.t(
                '有 $requests 項要求等你處理。請到電腦查看內容並決定是否允許。',
                requests == 1
                    ? 'Review one request on your desktop.'
                    : 'Review $requests requests on your desktop.',
              ),
              urgent: true,
            ),
          const SizedBox(height: 8),
          for (final d in devices) ...[GoalCard(d, session: s), const SizedBox(height: 18)],
        ],
        if (!pro && s.account != null && s.billingEnabled && (!links || count >= limit))
          Panel(
            children: [
              Text(c.t('用 Pro 查看詳細進度', 'See more with Pro'), style: c.text.titleMedium),
              const SizedBox(height: 6),
              Text(
                c.t(
                  '最多連結五台電腦，查看受阻原因、派工與預算。可遠端暫停、收尾，並依電腦授權繼續執行。',
                  'Follow up to five desktops. See delays, dispatch and spending. Pause, finish current work or resume with desktop permission.',
                ),
              ),
              const SizedBox(height: 12),
              OutlinedButton(onPressed: openPlans, child: Text(c.t('查看 Pro 方案', 'View Pro plans'))),
            ],
          ),
      ],
    );
  }

  Future<void> _pair(BuildContext c) async {
    if (session.demo) {
      await session.pair();
      return;
    }
    await Navigator.push(c, MaterialPageRoute(builder: (_) => PairPage(session)));
  }
}

String _time(BuildContext c, int seconds) =>
    TimeOfDay.fromDateTime(DateTime.fromMillisecondsSinceEpoch(seconds * 1000)).format(c);
String _when(BuildContext c, int seconds) {
  final date = DateTime.fromMillisecondsSinceEpoch(seconds * 1000);
  return '${MaterialLocalizations.of(c).formatShortDate(date)} · ${_time(c, seconds)}';
}

class DeviceHeading extends StatelessWidget {
  final Device device;
  final bool dark, included;
  const DeviceHeading(this.device, {super.key, this.dark = false, this.included = true});
  @override
  Widget build(BuildContext c) => Row(
    children: [
      Icon(Icons.desktop_windows_outlined, size: 21, color: dark ? Colors.white : c.colors.primary),
      const SizedBox(width: 10),
      Expanded(
        child: Text(
          device.linkName,
          maxLines: 2,
          overflow: TextOverflow.ellipsis,
          style: c.text.titleMedium?.copyWith(
            color: dark ? Colors.white : c.colors.onSurface,
            fontWeight: FontWeight.w700,
          ),
        ),
      ),
      const SizedBox(width: 6),
      ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 112),
        child: Tag(
          !included
              ? c.t('僅供管理', 'Manage only')
              : device.online
              ? c.t('已連線', 'Online')
              : c.t('離線', 'Offline'),
          shade: included && device.online ? const Color(0x2138ceab) : const Color(0x279399aa),
          fg: dark ? (included && device.online ? mint : Colors.white) : c.colors.onSurface,
        ),
      ),
    ],
  );
}

class GoalCard extends StatelessWidget {
  final Device device;
  final Session? session;
  const GoalCard(this.device, {super.key, this.session});

  @override
  Widget build(BuildContext c) {
    final d = device, s = session;
    final g = s == null || s.demo || s.account?.entitled == true ? d.goal : null;
    // Only a project link guarantees client-only execution. Older single-goal
    // links do not tell us the funding source, so keep their original units.
    final project = d.inbox != null;
    final limit = g?.budgetUsd;
    final used = g != null && limit != null && limit > 0
        ? (g.spentUsd / limit).clamp(0.0, 1.0).toDouble()
        : null;
    final share = used != null && used > 0 && used < 0.01 ? '<1%' : '${((used ?? 0) * 100).floor()}%';
    if (g != null && project && g.state == 'draft' && g.total == 0 && g.workers == 0) {
      return Panel(
        children: [
          DeviceHeading(d),
          const SizedBox(height: 12),
          Text(
            !d.online
                ? c.t('等待電腦上線', 'Waiting for desktop')
                : d.inbox?.result == 'pending'
                ? c.t('等待電腦接收', 'Waiting for receipt')
                : !d.available
                ? c.t('等待電腦確認', 'Awaiting confirmation')
                : s?.hasKey(d) == true
                ? c.t('可以交辦新需求', 'Ready for your request')
                : c.message('project_pair'),
            style: c.text.titleMedium,
          ),
          const SizedBox(height: 5),
          Text(
            c.t(
              '專案由電腦指定。收到需求後會先檢查可用工具與額度。',
              'The desktop chooses the project and checks available tools and quota first.',
            ),
          ),
        ],
      );
    }
    final progress = g ?? d.progress;
    final title = g != null && d.awaitingPlanReview
        ? c.t('計畫已備妥', 'Plan ready')
        : g != null
        ? c.state(g.state)
        : progress == null
        ? c.t('等待電腦同步', 'Waiting for first update')
        : d.online
        ? c.t('整合進度', 'Integration progress')
        : c.t('上次進度', 'Last progress');
    final ratio = progress == null ? 0 : (progress.fraction * 100).round();
    return DecoratedBox(
      decoration: BoxDecoration(
        color: c.colors.surface,
        borderRadius: BorderRadius.circular(24),
        border: Border.all(color: c.colors.outlineVariant),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            padding: const EdgeInsets.fromLTRB(19, 16, 19, 19),
            decoration: BoxDecoration(
              borderRadius: s == null || g == null
                  ? BorderRadius.circular(24)
                  : const BorderRadius.vertical(top: Radius.circular(24)),
              gradient: const LinearGradient(
                colors: [Color(0xff102939), ink],
                begin: Alignment.topLeft,
                end: Alignment.bottomRight,
              ),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                // An offline example must never look like a live connection.
                if (s == null)
                  Row(
                    children: [
                      const Icon(Icons.desktop_windows_outlined, size: 20, color: mint),
                      const SizedBox(width: 9),
                      Expanded(
                        child: Text(
                          c.t('離線示範 · 含 Pro 功能', 'Offline demo · Includes Pro features'),
                          style: c.text.labelLarge?.copyWith(color: mint),
                        ),
                      ),
                    ],
                  )
                else
                  DeviceHeading(d, dark: true),
                const SizedBox(height: 20),
                Row(
                  children: [
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            title,
                            style: c.text.titleLarge?.copyWith(
                              color: Colors.white,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                          if (progress != null) ...[
                            const SizedBox(height: 7),
                            Text(
                              c.t(
                                '已整合 ${progress.integrated} / ${progress.total} 項任務',
                                '${progress.integrated} / ${progress.total} tickets integrated',
                              ),
                              style: const TextStyle(color: Color(0xffc0d6e0), height: 1.4),
                            ),
                          ],
                        ],
                      ),
                    ),
                    if (progress != null) ...[
                      const SizedBox(width: 10),
                      SizedBox.square(
                        dimension: 80,
                        child: Stack(
                          alignment: Alignment.center,
                          fit: StackFit.expand,
                          children: [
                            CircularProgressIndicator(
                              value: progress.fraction,
                              backgroundColor: const Color(0xff2e4350),
                              color: mint,
                              strokeCap: StrokeCap.round,
                              strokeWidth: 7,
                              semanticsLabel: c.t('整合進度', 'Integration progress'),
                            ),
                            Center(
                              child: Padding(
                                padding: const EdgeInsets.all(6),
                                child: FittedBox(
                                  fit: BoxFit.scaleDown,
                                  child: Text(
                                    '$ratio%',
                                    style: const TextStyle(
                                      color: Colors.white,
                                      fontSize: 24,
                                      fontWeight: FontWeight.w700,
                                    ),
                                  ),
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ],
                  ],
                ),
                if (g != null) ...[
                  const SizedBox(height: 20),
                  const Divider(color: Color(0x32ffffff), height: 1),
                  const SizedBox(height: 14),
                  _StatusCounts(g, d.decisions),
                ],
              ],
            ),
          ),
          if (g != null && s != null)
            Padding(
              padding: const EdgeInsets.fromLTRB(18, 15, 18, 14),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Wrap(
                    alignment: WrapAlignment.spaceBetween,
                    spacing: 14,
                    runSpacing: 9,
                    children: [
                      Text(c.t('代理上限 ${g.workers} 個', 'Agent limit ${g.workers}'), style: c.text.labelLarge),
                      if (!project)
                        Text(
                          'USD ${g.spentUsd.toStringAsFixed(2)}${g.budgetUsd == null ? '' : ' / ${g.budgetUsd!.toStringAsFixed(2)}'}',
                          style: c.text.labelLarge,
                        )
                      else if (used != null)
                        Text(c.t('工作量已用 $share', '$share of workload limit used'), style: c.text.labelLarge),
                    ],
                  ),
                  if (used != null)
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 10),
                      child: LinearProgressIndicator(
                        value: used,
                        semanticsLabel: project ? c.t('已用工作量', 'Workload used') : c.t('已用預算', 'Budget used'),
                        borderRadius: BorderRadius.circular(10),
                        minHeight: 6,
                      ),
                    ),
                  if (project)
                    Text(
                      c.t(
                        '只用用戶端額度或本機模型，不會改用付費 API。',
                        'Uses client quota or a local model. No switch to API billing.',
                      ),
                      style: c.text.bodySmall?.copyWith(color: c.subtle),
                    ),
                  if (g.dispatch.isNotEmpty)
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 6),
                      child: DispatchPreview(deviceId: d.id, counts: g.dispatch, project: project),
                    ),
                  if (!d.online)
                    Text(c.t('電腦離線，顯示上次收到的進度。', 'Desktop offline. Showing the last update.'))
                  else if (g.atBudget)
                    Text(
                      project
                          ? c.t('已達工作量上限，請到電腦查看。', 'Workload limit reached. Review it on the desktop.')
                          : c.t('已達預算上限，請到電腦查看。', 'Budget reached. Review it on the desktop.'),
                    )
                  else if (g.state == 'paused' && (!d.allowResume || !s.account!.entitled))
                    Text(
                      !s.demo && !s.billingEnabled && !s.account!.entitled
                          ? c.t('請在電腦上繼續執行。', 'Resume on your desktop.')
                          : c.t(
                              '請在電腦上繼續執行。遠端繼續需 Pro 和電腦端授權。',
                              'Resume on desktop. Remote resume needs Pro and desktop permission.',
                            ),
                    ),
                  if (d.command case final receipt?)
                    Semantics(
                      liveRegion: true,
                      child: Text(
                        '${c.action(receipt.action)} · ${c.message(receipt.result)}',
                        style: c.text.bodyMedium,
                      ),
                    ),
                  if (s.fresh)
                    for (final a in ['pause', 'drain', 'resume'])
                      if (d.allows(a, s.account!))
                        Padding(
                          padding: const EdgeInsets.only(top: 6),
                          child: a == 'drain'
                              ? OutlinedButton.icon(
                                  onPressed: s.busy ? null : () => operate(c, s, d, a),
                                  icon: const Icon(Icons.hourglass_bottom_rounded),
                                  label: Text(c.action(a)),
                                )
                              : FilledButton.icon(
                                  onPressed: s.busy ? null : () => operate(c, s, d, a),
                                  icon: Icon(a == 'resume' ? Icons.play_arrow_rounded : Icons.pause_rounded),
                                  label: Text(c.action(a)),
                                ),
                        ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}

class _StatusCounts extends StatelessWidget {
  final Goal goal;
  final int decisions;
  const _StatusCounts(this.goal, this.decisions);

  @override
  Widget build(BuildContext c) {
    final entries = [
      (c.t('進行中', 'Working'), goal.working, false),
      (c.t('等候中', 'Waiting'), goal.waiting, false),
      (c.t('受阻', 'Blocked'), goal.blocked, false),
      (c.t('等你處理', 'Needs you'), decisions, decisions > 0),
    ];
    final base = DefaultTextStyle.of(c).style;
    final digits = base.copyWith(fontWeight: FontWeight.w700, fontSize: 22);
    final caption = base.copyWith(
      fontSize: 13,
      fontWeight: MediaQuery.boldTextOf(c) ? FontWeight.bold : null,
    );
    final scaler = MediaQuery.textScalerOf(c);
    double width(String text, TextStyle style) => TextPainter.computeWidth(
      text: TextSpan(text: text, style: style),
      textDirection: Directionality.of(c),
      locale: Localizations.localeOf(c),
      textScaler: scaler,
    );

    // A phone can fit four small counts but only two translated labels at
    // larger text sizes. Measure both before assigning columns, without
    // shrinking the user's type or splitting a number across lines.
    final required = [
      for (final (label, count, _) in entries) ...[width(label, caption), width('$count', digits)],
    ].reduce((a, b) => a > b ? a : b).ceilToDouble();
    return LayoutBuilder(
      builder: (context, bounds) {
        const gap = 8.0;
        final columns = [
          4,
          2,
          1,
        ].firstWhere((n) => n * required + (n - 1) * gap <= bounds.maxWidth, orElse: () => 1);
        return Wrap(
          spacing: gap,
          runSpacing: 12,
          children: [
            for (final (label, count, attention) in entries)
              SizedBox(
                width: (bounds.maxWidth - (columns - 1) * gap) / columns,
                child: Semantics(
                  container: true,
                  label: '$label $count',
                  excludeSemantics: true,
                  child: Wrap(
                    direction: columns == 1 ? Axis.horizontal : Axis.vertical,
                    crossAxisAlignment: columns == 1 ? WrapCrossAlignment.center : WrapCrossAlignment.start,
                    spacing: columns == 1 ? 12 : 0,
                    children: [
                      Text('$count', style: digits.copyWith(color: attention ? amber : Colors.white)),
                      Text(
                        label,
                        style: caption.copyWith(color: attention ? amber : const Color(0xffc0d6e0)),
                      ),
                    ],
                  ),
                ),
              ),
          ],
        );
      },
    );
  }
}

class PairPage extends StatefulWidget {
  final Session session;
  const PairPage(this.session, {super.key});
  @override
  State<PairPage> createState() => _PairPageState();
}

class _PairPageState extends State<PairPage> {
  Pairing? pairing;
  bool requests = false;
  bool get canRequest => widget.session.requestsEnabled && widget.session.account?.entitled == true;
  String? error;
  Timer? ticker;
  late final Set<String> existing;
  @override
  void initState() {
    super.initState();
    existing = widget.session.devices.map((d) => d.id).toSet();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _generate();
    });
    ticker = Timer.periodic(const Duration(seconds: 1), (timer) {
      if (!mounted) return;
      if (!widget.session.signedIn ||
          widget.session.devices.any((d) => !existing.contains(d.id) && d.online && d.progress != null)) {
        timer.cancel();
        if (ModalRoute.of(context)?.isCurrent == true) Navigator.pop(context);
        return;
      }
      setState(() {});
    });
  }

  @override
  void dispose() {
    ticker?.cancel();
    super.dispose();
  }

  Future<void> _generate() async {
    setState(() {
      pairing = null;
      error = null;
    });
    try {
      final result = await widget.session.pair(requests: requests);
      if (mounted) setState(() => pairing = result);
    } catch (e) {
      if (mounted) setState(() => error = issue(e));
    }
  }

  Widget _command(BuildContext c) => Panel(
    children: [
      SelectableText(
        widget.session.relay.pairingCommand(requests: requests) ??
            c.t('請確認轉送服務位址。', 'Check the relay address.'),
        style: const TextStyle(fontFamily: 'monospace', fontSize: 16),
      ),
    ],
  );

  @override
  Widget build(BuildContext c) =>
      ListenableBuilder(listenable: widget.session, builder: (c, _) => _content(c));

  Widget _content(BuildContext c) {
    // The project code includes a private key. If access changes while the
    // page is open, stop offering that code and let the user return to Devices.
    if (requests && !canRequest) {
      return Scaffold(
        appBar: AppBar(title: Text(c.t('連結電腦', 'Link desktop'))),
        body: PageBody(
          children: [
            Notice(
              widget.session.account?.entitled == true
                  ? c.t('目前無法從手機交辦新需求。', 'Project requests are currently unavailable.')
                  : c.message('pro_required'),
              urgent: true,
            ),
            FilledButton(onPressed: () => Navigator.pop(c), child: Text(c.t('返回裝置', 'Back to Devices'))),
          ],
        ),
      );
    }
    final left = (pairing?.expiresAt ?? 0) - now;
    // The server reserves a device before the desktop asks its owner to
    // confirm. Keep the full account ID visible until the first heartbeat.
    final waiting = widget.session.devices.where((d) => !existing.contains(d.id));
    final awaitingDesktop = waiting.isNotEmpty;
    final reference = requests && waiting.length == 1 ? waiting.first.reference : null;
    return Scaffold(
      appBar: AppBar(title: Text(c.t('連結電腦', 'Link desktop'))),
      body: PageBody(
        children: [
          if (widget.session.account case final a?) ...[
            Text(c.t("在電腦確認帳號", "Confirm this account on your desktop"), style: c.text.titleMedium),
            SelectableText(a.email ?? "#${a.id}"),
            if (reference != null) Text(c.t('手機連結代號　$reference', 'Phone link reference · $reference')),
            const SizedBox(height: 18),
          ],
          if (canRequest)
            SwitchListTile.adaptive(
              contentPadding: EdgeInsets.zero,
              title: Text(c.t('允許交辦', 'Allow requests')),
              subtitle: Text(c.t('限這支手機，電腦只授權一個專案。', 'Only this phone and one desktop-approved project.')),
              value: requests,
              onChanged: awaitingDesktop || widget.session.busy
                  ? null
                  : (enabled) {
                      requests = enabled;
                      _generate();
                    },
            ),
          const SizedBox(height: 10),
          if (requests) ...[
            Text(c.t('在 Mac 授權專案', 'Authorize a project on Mac'), style: c.text.titleLarge),
            const SizedBox(height: 8),
            Text(
              c.t(
                '用 Aixlarity Local 開啟專案，按視窗上方的「連結手機」，貼上完整配對碼。核對帳號、專案和工具，再按「授權這個專案」。',
                'Open the project in Aixlarity Local. Click Link phone in the title bar and paste the complete code. Check the account, project and tools before clicking Allow this project.',
              ),
            ),
            const SizedBox(height: 8),
            ExpansionTile(
              tilePadding: EdgeInsets.zero,
              title: Text(c.t('用終端機配對', 'Pair in a terminal')),
              children: [
                Text(
                  c.t(
                    '在要授權的專案資料夾執行以下指令。核對帳號、專案和工具，再輸入 yes。',
                    'Run this in the project folder. Check the account, project and tools before typing yes.',
                  ),
                ),
                const SizedBox(height: 10),
                _command(c),
              ],
            ),
            const SizedBox(height: 6),
            Text(
              c.t(
                '只用用戶端額度或本機模型，結果需在電腦套用。',
                'Only client quota or local models are used. Apply results on the desktop.',
              ),
            ),
          ] else ...[
            Text(c.t('在電腦上開啟終端機', 'Open a terminal on your desktop'), style: c.text.headlineSmall),
            const SizedBox(height: 10),
            Text(
              c.t(
                '進入專案資料夾，執行第一行取得完整目標 ID，再用它取代第二行的 FULL_GOAL_ID。',
                'In your project folder, run the first line. Replace FULL_GOAL_ID on the second line with the full ID.',
              ),
            ),
            const SizedBox(height: 16),
            _command(c),
          ],
          const SizedBox(height: 12),
          if (requests)
            Text(
              c.t(
                '需求加密轉送，30 秒內有效。電腦解密後，所選工具可能將需求和專案內容傳給服務商。',
                'Encrypted requests expire after 30 seconds. After decryption on the desktop, the selected tool may send the request and project content to its provider.',
              ),
            ),
          if (!requests && (widget.session.billingEnabled || widget.session.account?.entitled == true))
            Text(
              c.t(
                '只有想讓手機遠端繼續時，才加上 --allow-resume。這項功能需要 Pro，可能耗用 AI 額度。',
                'Only add --allow-resume to allow remote resume. It requires Pro and may consume your AI allowance.',
              ),
            ),
          const SizedBox(height: 20),
          Text(c.t('在電腦上確認配對', 'Confirm pairing on your desktop'), style: c.text.titleLarge),
          const SizedBox(height: 14),
          if (awaitingDesktop)
            Notice(
              requests
                  ? c.t(
                      '電腦已收到配對碼。先比對上方帳號，確認專案和工具後再授權。',
                      'Code received. Check the account above, project and tools on the desktop before allowing requests.',
                    )
                  : c.t(
                      '電腦已收到配對碼。請比對上方帳號，相同才輸入 yes。',
                      'Check the account shown above. Only type yes on the desktop if it matches.',
                    ),
            )
          else if (left > 0)
            Panel(
              children: [
                if (requests) ...[
                  SelectableText(
                    pairing!.code,
                    style: TextStyle(
                      fontSize: 19,
                      fontFamily: 'monospace',
                      fontWeight: FontWeight.w600,
                      color: c.colors.primary,
                    ),
                  ),
                  const SizedBox(height: 8),
                  Text(
                    c.t(
                      '配對碼含私人金鑰，不要傳給他人。剪貼簿可能會同步到其他裝置。',
                      'This code contains your private key. Keep it secret. Your clipboard may sync with other devices.',
                    ),
                  ),
                  TextButton.icon(
                    icon: const Icon(Icons.copy_rounded, size: 18),
                    label: Text(c.t('複製完整配對碼', 'Copy complete code')),
                    onPressed: () async {
                      final code = pairing;
                      if (!canRequest || code == null || code.expiresAt <= now) return;
                      try {
                        await Clipboard.setData(ClipboardData(text: code.code));
                        if (c.mounted) {
                          notify(
                            c,
                            c.t(
                              '已複製，請只貼到自己電腦的配對欄位。',
                              'Copied. Paste only in the pairing prompt on your computer.',
                            ),
                          );
                        }
                      } catch (_) {
                        if (c.mounted) {
                          notify(c, c.t('無法複製，請手動輸入。', 'Could not copy. Enter the code manually.'));
                        }
                      }
                    },
                  ),
                ] else
                  FittedBox(
                    fit: BoxFit.scaleDown,
                    child: Text(
                      pairing!.code,
                      style: TextStyle(
                        fontSize: 32,
                        fontWeight: FontWeight.w700,
                        fontFamily: 'monospace',
                        letterSpacing: 3,
                        color: c.colors.primary,
                      ),
                    ),
                  ),
                const SizedBox(height: 8),
                Text(c.t('剩餘 $left 秒', 'Expires in $left seconds'), textAlign: TextAlign.center),
              ],
            )
          else if (pairing != null || error != null) ...[
            Notice(error == null ? c.t('配對碼已失效。', 'Pairing code expired.') : c.message(error)),
            FilledButton(onPressed: _generate, child: Text(c.t('取得新配對碼', 'Get another code'))),
          ] else
            const Center(child: CircularProgressIndicator.adaptive()),
          Notice(
            c.t(
              '只在自己的電腦輸入配對碼。確認帳號相同再輸入 yes，連結成功後會自動返回。',
              'Enter this code on your computer only. Type yes if the account matches. This screen closes when linked.',
            ),
          ),
        ],
      ),
    );
  }
}
