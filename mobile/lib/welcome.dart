import 'package:flutter/material.dart';

import 'common.dart';
import 'dashboard.dart';
import 'demo.dart';
import 'request_draft.dart';

/// A short offline path into the same composer that paired users see.
/// Suggestions are local, never sent as a side effect of picking one.
class Welcome extends StatelessWidget {
  final RequestDraft draft;
  final VoidCallback login;
  static final _sample = Demo().devices.first;
  final bool editing;
  const Welcome(this.draft, {super.key, required this.login, required this.editing});

  @override
  Widget build(BuildContext c) {
    final s = draft.session;
    return SafeArea(
      top: false,
      bottom: false,
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 600),
          child: LayoutBuilder(
            builder: (c, box) => editing && box.maxHeight < 90
                ? const SizedBox.shrink()
                : SingleChildScrollView(
                    keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
                    padding: const EdgeInsets.symmetric(horizontal: 18),
                    child: ConstrainedBox(
                      constraints: BoxConstraints(minHeight: box.maxHeight),
                      child: Column(
                        mainAxisAlignment: MainAxisAlignment.center,
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          if (editing && box.maxHeight > 158) ...[
                            Center(
                              child: CustomPaint(
                                size: const Size(214, 66),
                                painter: _Delegation(c.colors.primary),
                              ),
                            ),
                            const SizedBox(height: 15),
                            Text(
                              c.t('預覽如何分工', 'Preview the workflow'),
                              textAlign: TextAlign.center,
                              style: c.text.titleLarge,
                            ),
                            const SizedBox(height: 6),
                          ],
                          if (!editing) ...[
                            const SizedBox(height: 12),
                            Text(
                              c.t('隨時掌握代理進度', 'Keep your agents in view'),
                              style: c.text.headlineSmall?.copyWith(
                                fontSize: box.maxHeight < 470 ? 23 : 27,
                                letterSpacing: -.4,
                                fontWeight: FontWeight.w700,
                              ),
                            ),
                            const SizedBox(height: 8),
                            Text(
                              c.planSummary,
                              style: c.text.bodyLarge?.copyWith(color: c.subtle, height: 1.4),
                            ),
                            const SizedBox(height: 18),
                            if (s.error != null) Notice(c.message(s.error), urgent: true),
                            GoalCard(_sample),
                            const SizedBox(height: 12),
                            FilledButton.icon(
                              onPressed: login,
                              icon: const Icon(Icons.arrow_forward_rounded, size: 19),
                              style: FilledButton.styleFrom(
                                minimumSize: const Size(44, 52),
                                padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 13),
                              ),
                              label: Text(
                                c.t('免費註冊或登入', 'Sign up free or sign in'),
                                textAlign: TextAlign.center,
                              ),
                            ),
                          ],
                          const SizedBox(height: 10),
                          if (editing || draft.focus.hasFocus)
                            ListenableBuilder(
                              listenable: draft.editor,
                              builder: (c, _) {
                                return Column(
                                  crossAxisAlignment: CrossAxisAlignment.stretch,
                                  children: [
                                    if (draft.editor.text.isEmpty)
                                      Wrap(
                                        alignment: WrapAlignment.center,
                                        spacing: 8,
                                        runSpacing: 3,
                                        children: [
                                          for (final (icon, label, goal) in [
                                            (
                                              Icons.task_alt_rounded,
                                              c.t('補上測試', 'Add tests'),
                                              c.t(
                                                '找出缺少測試的模組，分別補上測試並驗證。',
                                                'Find modules missing tests, add tests to each and verify the results.',
                                              ),
                                            ),
                                            (
                                              Icons.article_outlined,
                                              c.t('寫文件', 'Write docs'),
                                              c.t(
                                                '更新使用說明，為每個指令加上可驗證的範例。',
                                                'Update the guide and add a working example for each command.',
                                              ),
                                            ),
                                            (
                                              Icons.tune_rounded,
                                              c.t('改善介面', 'Polish UI'),
                                              c.t(
                                                '檢查小螢幕的排版，修正文字被截斷和按鈕太小的問題。',
                                                'Check small screens and fix clipped text and small tap targets.',
                                              ),
                                            ),
                                          ])
                                            ActionChip(
                                              avatar: Icon(icon, size: 17, color: c.colors.primary),
                                              label: Text(label),
                                              labelStyle: c.text.labelMedium,
                                              padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 4),
                                              shape: const StadiumBorder(),
                                              backgroundColor: c.colors.surface,
                                              onPressed: () => draft.example(goal),
                                            ),
                                        ],
                                      ),
                                    const SizedBox(height: 5),
                                    Text(
                                      c.t('先試寫需求，只在這支手機預覽。', 'Draft here. Preview stays on this phone.'),
                                      textAlign: TextAlign.center,
                                      style: c.text.bodySmall?.copyWith(color: c.subtle),
                                    ),
                                  ],
                                );
                              },
                            ),
                          const SizedBox(height: 6),
                        ],
                      ),
                    ),
                  ),
          ),
        ),
      ),
    );
  }
}

// One request, three independent tickets, then a single review. Use the
// same visual grammar as the desktop timeline, without fabricated counters.
class _Delegation extends CustomPainter {
  final Color color;
  _Delegation(this.color);
  @override
  void paint(Canvas canvas, Size size) {
    final center = size.height / 2;
    final track = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.65
      ..strokeCap = StrokeCap.round
      ..color = color.withValues(alpha: .32);
    final bar = Paint()
      ..style = PaintingStyle.fill
      ..color = color;
    for (final (n, left, width) in [(-1, 69.0, 53.0), (0, 87.0, 58.0), (1, 77.0, 35.0)]) {
      final y = center + n * center * .68;
      final line = Path()
        ..moveTo(31, center)
        ..cubicTo(56, center, 42, y, 70, y)
        ..lineTo(144, y)
        ..cubicTo(171, y, 159, center, 184, center);
      canvas.drawPath(line, track);
      bar.color = color.withValues(
        alpha: n == 0
            ? 1
            : n == -1
            ? 0.58
            : 0.38,
      );
      canvas.drawRRect(
        RRect.fromRectAndRadius(Rect.fromLTWH(left, y - 4, width, 8), const Radius.circular(4)),
        bar,
      );
    }
    bar.color = color;
    canvas.drawCircle(
      Offset(22, center),
      8.5,
      track
        ..color = color
        ..strokeWidth = 3,
    );
    canvas.drawCircle(Offset(194, center), 10.5, bar);
    final check = Path()
      ..moveTo(189.7, center)
      ..relativeLineTo(3.1, 3.1)
      ..relativeLineTo(5.7, -6.2);
    canvas.drawPath(
      check,
      track
        ..color = color == mint ? ink : Colors.white
        ..strokeWidth = 2,
    );
  }

  @override
  bool shouldRepaint(_Delegation oldDelegate) => color != oldDelegate.color;
}
