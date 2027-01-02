import 'package:flutter/material.dart';
import 'common.dart';
import 'model.dart';

extension on DispatchReason {
  String label(BuildContext c) => switch (this) {
    DispatchReason.ready => c.t('下一批可派工', 'Ready for the next batch'),
    DispatchReason.prerequisite => c.t('等前置任務整合', 'Waiting for prerequisites'),
    DispatchReason.checkDependency => c.t('等其他任務完成才能驗收', 'Checks need another ticket’s work'),
    DispatchReason.overlap => c.t('檔案範圍重疊', 'Overlapping files'),
    DispatchReason.workers => c.t('代理名額已滿', 'No free agents'),
    DispatchReason.providerCapacity => c.t('服務名額已滿', 'Service at capacity'),
    DispatchReason.cooldown => c.t('服務暫時限制用量', 'Service rate limit'),
    DispatchReason.quota => c.t('服務額度不足', 'Low service quota'),
    DispatchReason.budget => c.t('目標剩餘預算不足', 'Low goal budget'),
    DispatchReason.held => c.t('已暫緩', 'On hold'),
    DispatchReason.planning => c.t('等候新計畫', 'Waiting for the new plan'),
    DispatchReason.draining => c.t('收尾中，暫不派新任務', 'Finishing current work'),
  };
}

/// The preview is read-only. A paused or draft goal can have a next batch
/// without being authorized to start any of it.
class DispatchPreview extends StatefulWidget {
  final String deviceId;
  final Map<DispatchReason, int> counts;
  final bool project;
  DispatchPreview({required this.deviceId, required this.counts, this.project = false})
    : super(key: PageStorageKey('dispatch-$deviceId'));

  @override
  State<DispatchPreview> createState() => _DispatchPreviewState();
}

class _DispatchPreviewState extends State<DispatchPreview> {
  final controller = ExpansibleController();

  @override
  void dispose() {
    controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext c) {
    final counts = widget.counts;
    final ready = counts[DispatchReason.ready] ?? 0;
    final waiting = counts.values.fold(0, (sum, n) => sum + n) - ready;
    final title = c.t('派工預覽', 'Dispatch preview');
    final summary = c.t('可派工 $ready 項 · 等候 $waiting 項', '$ready ready · $waiting waiting');
    final tint = Color.alphaBlend(c.colors.primary.withValues(alpha: .07), c.colors.surface);
    return Material(
      borderRadius: BorderRadius.circular(14),
      clipBehavior: Clip.antiAlias,
      color: tint,
      child: Expansible(
        controller: controller,
        headerBuilder: (context, animation) {
          final toggle = controller.isExpanded ? controller.collapse : controller.expand;
          // Only the header is tappable. A semantic boundary here keeps iOS
          // from targeting the center of the entire goal card or open preview.
          return Semantics(
            container: true,
            excludeSemantics: true,
            button: true,
            expanded: controller.isExpanded,
            label: title,
            value: summary,
            onTap: toggle,
            child: InkWell(
              onTap: toggle,
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 16),
                child: Row(
                  children: [
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            title,
                            style: c.text.titleSmall?.copyWith(
                              color: c.colors.onSurface,
                              fontWeight: FontWeight.w700,
                            ),
                          ),
                          const SizedBox(height: 3),
                          Text(summary, style: c.text.bodySmall?.copyWith(color: c.subtle, height: 1.5)),
                        ],
                      ),
                    ),
                    const SizedBox(width: 8),
                    RotationTransition(
                      turns: animation.drive(Tween<double>(begin: 0, end: .5)),
                      child: Icon(Icons.expand_more, color: c.colors.primary),
                    ),
                  ],
                ),
              ),
            ),
          );
        },
        bodyBuilder: (context, animation) => Padding(
          padding: const EdgeInsets.fromLTRB(14, 0, 14, 14),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Divider(height: 1, color: c.colors.outlineVariant),
              const SizedBox(height: 6),
              for (final entry in counts.entries) _line(c, entry.key, entry.value),
              const SizedBox(height: 8),
              Semantics(
                container: true,
                child: Text(
                  c.t(
                    '預覽只顯示任務數量，實際派工時間由電腦決定。',
                    'This preview shows ticket counts only. Your desktop decides when work starts.',
                  ),
                  style: c.text.bodySmall?.copyWith(color: c.subtle, height: 1.5),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _line(BuildContext c, DispatchReason reason, int count) {
    final label = widget.project && reason == DispatchReason.budget
        ? c.t('剩餘工作量不足', 'Insufficient workload remaining')
        : reason.label(c);
    final color = reason == DispatchReason.ready ? c.colors.primary : c.colors.onSurface;
    return Semantics(
      container: true,
      excludeSemantics: true,
      label: c.t('$label，$count 項任務', '$label, $count ${count == 1 ? 'ticket' : 'tickets'}'),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 5),
        child: Row(
          children: [
            Expanded(
              child: Text(label, style: c.text.bodyMedium?.copyWith(color: color)),
            ),
            const SizedBox(width: 12),
            ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 82),
              child: FittedBox(
                fit: BoxFit.scaleDown,
                child: Text(
                  '$count',
                  style: c.text.titleSmall?.copyWith(color: color, fontWeight: FontWeight.w700),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
