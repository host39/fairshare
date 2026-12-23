import 'package:fl_chart/fl_chart.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:fairshare/core/widgets/pull_to_refresh.dart';
import 'package:fairshare/core/auth/session.dart';
import 'package:fairshare/core/config/config_provider.dart';
import 'package:fairshare/core/money/money.dart';
import 'package:fairshare/core/utils/dates.dart';
import 'package:fairshare/core/widgets/category_icon.dart';
import 'package:fairshare/core/widgets/pickers.dart';
import 'package:fairshare/features/categories/presentation/category_badge.dart';
import 'package:fairshare/features/categories/presentation/providers.dart';
import 'package:fairshare/core/widgets/states.dart';
import 'package:fairshare/features/groups/domain/group.dart';
import 'package:fairshare/features/groups/domain/stats.dart';
import 'package:fairshare/features/groups/presentation/providers.dart';

class GroupStatsTab extends ConsumerStatefulWidget {
  const GroupStatsTab({super.key, required this.group});

  final Group group;

  @override
  ConsumerState<GroupStatsTab> createState() => _GroupStatsTabState();
}

class _GroupStatsTabState extends ConsumerState<GroupStatsTab> {
  /// The currency the person chose here. Until they choose one, the stats
  /// follow the group's default, read on every build so that changing it in
  /// settings shows up without reopening the group.
  String? _picked;

  String get _currency => _picked ?? widget.group.defaultCurrency;

  Future<void> _pick() async {
    final code = await pickCurrency(context, selected: _currency);
    if (code != null && mounted) setState(() => _picked = code);
  }

  @override
  Widget build(BuildContext context) {
    final key = (groupId: widget.group.id, currency: _currency);
    final stats = ref.watch(statsProvider(key));
    return PullToRefresh(
      onRefresh: () async {
        ref.invalidate(statsProvider(key));
        await ref.read(statsProvider(key).future);
      },
      child: AsyncView(
        value: stats,
        onRetry: () => ref.invalidate(statsProvider(key)),
        data: (s) => ListView(
          physics: const AlwaysScrollableScrollPhysics(),
          padding: const EdgeInsets.fromLTRB(16, 8, 16, 96),
          children: [
            _CurrencyNote(currency: s.currency, onChange: _pick),
            const SizedBox(height: 8),
            Row(
              children: [
                Expanded(
                  child: StatsTotal(
                    stats: s,
                    label: 'Group spending in the past year',
                  ),
                ),
              ],
            ),
            if (s.isEmpty)
              const EmptyState(
                icon: Icons.insights_rounded,
                title: 'No spending yet',
                message: 'Charts appear once there are expenses.',
              )
            else ...[
              const SizedBox(height: 16),
              CategoryChart(stats: s),
              const SizedBox(height: 16),
              MonthChart(stats: s),
              const SizedBox(height: 16),
              _MemberTable(stats: s, group: widget.group),
            ],
          ],
        ),
      ),
    );
  }
}

/// Stats cover one currency; say which, and let the person pick another.
class _CurrencyNote extends StatelessWidget {
  const _CurrencyNote({required this.currency, required this.onChange});

  final String currency;
  final VoidCallback onChange;

  @override
  Widget build(BuildContext context) => Row(
    children: [
      Expanded(
        child: Text(
          'Only expenses in $currency are counted.',
          style: Theme.of(context).textTheme.bodySmall
              ?.copyWith(color: Theme.of(context).colorScheme.onSurfaceVariant),
        ),
      ),
      TextButton.icon(
        onPressed: onChange,
        icon: const Icon(Icons.currency_exchange_rounded, size: 18),
        label: const Text('Change currency'),
      ),
    ],
  );
}

class StatsTotal extends ConsumerWidget {
  const StatsTotal({super.key, required this.stats, required this.label});

  final Stats stats;
  final String label;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final info = ref.watch(configValueProvider).currency(stats.currency);
    final text = Theme.of(context).textTheme;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(label, style: text.labelLarge),
        Text(Money.format(stats.totalSpent, info), style: text.headlineSmall),
      ],
    );
  }
}

/// Donut of spending by category with a legend.
class CategoryChart extends ConsumerWidget {
  const CategoryChart({super.key, required this.stats});

  final Stats stats;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final config = ref.watch(configValueProvider);
    final catalog = ref.watch(categoryCatalogProvider);
    final info = config.currency(stats.currency);
    final total = stats.byCategory.fold<int>(0, (a, c) => a + c.amount);
    final items = [...stats.byCategory]
      ..sort((a, b) => b.amount.compareTo(a.amount));
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('By category', style: Theme.of(context).textTheme.titleMedium),
            const SizedBox(height: 12),
            SizedBox(
              height: 180,
              child: PieChart(
                PieChartData(
                  centerSpaceRadius: 48,
                  sectionsSpace: 2,
                  sections: [
                    for (final c in items)
                      PieChartSectionData(
                        value: c.amount.toDouble(),
                        color: categoryVisual(
                          c.category,
                          icon: catalog.find(c.category).icon,
                          group: catalog.find(c.category).group,
                        ).color,
                        radius: 34,
                        showTitle: false,
                      ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: 12),
            for (final c in items)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 4),
                child: Row(
                  children: [
                    CategoryBadge(category: c.category, size: 28),
                    const SizedBox(width: 10),
                    Expanded(
                      child: _Figures(
                        name: catalog.find(c.category).name,
                        figures: [
                          if (total != 0)
                            Text(
                              '${(c.amount * 100 / total).round()}%',
                              style: TextStyle(
                                color: Theme.of(context)
                                    .colorScheme
                                    .onSurfaceVariant,
                              ),
                            ),
                          Text(Money.format(c.amount, info, compact: true)),
                        ],
                      ),
                    ),
                  ],
                ),
              ),
          ],
        ),
      ),
    );
  }
}

/// Bars of spending per month over the stats window (the past year up to
/// today), with quiet months shown as empty bars.
class MonthChart extends ConsumerWidget {
  const MonthChart({super.key, required this.stats});

  final Stats stats;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final scheme = Theme.of(context).colorScheme;
    final info = ref.watch(configValueProvider).currency(stats.currency);
    final today = Dates.today();
    final start = DateTime(today.year - 1, today.month);
    final months = fillMonths(
      stats.byMonth,
      first: Dates.toApi(start).substring(0, 7),
      last: Dates.toApi(today).substring(0, 7),
    );
    final unit = Money.pow10(info.exponent);
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('By month', style: Theme.of(context).textTheme.titleMedium),
            Text(
              '${Dates.monthTitle(start)} to ${Dates.monthTitle(today)}',
              style: Theme.of(context).textTheme.bodySmall
                  ?.copyWith(color: scheme.onSurfaceVariant),
            ),
            const SizedBox(height: 16),
            SizedBox(
              height: 180,
              child: BarChart(
                BarChartData(
                  gridData: const FlGridData(show: false),
                  borderData: FlBorderData(show: false),
                  barTouchData: BarTouchData(
                    touchTooltipData: BarTouchTooltipData(
                      getTooltipItem: (group, _, rod, _) => BarTooltipItem(
                        Money.format(months[group.x].amount, info),
                        TextStyle(color: scheme.onInverseSurface),
                      ),
                      getTooltipColor: (_) => scheme.inverseSurface,
                    ),
                  ),
                  titlesData: FlTitlesData(
                    leftTitles: const AxisTitles(),
                    rightTitles: const AxisTitles(),
                    topTitles: const AxisTitles(),
                    bottomTitles: AxisTitles(
                      sideTitles: SideTitles(
                        showTitles: true,
                        getTitlesWidget: (value, meta) => SideTitleWidget(
                          meta: meta,
                          child: Text(
                            Dates.monthLabel(months[value.toInt()].month),
                            style: Theme.of(context).textTheme.labelSmall,
                          ),
                        ),
                      ),
                    ),
                  ),
                  barGroups: [
                    for (var i = 0; i < months.length; i++)
                      BarChartGroupData(
                        x: i,
                        barRods: [
                          BarChartRodData(
                            toY: months[i].amount / unit,
                            color: scheme.primary,
                            width: 18,
                            borderRadius: BorderRadius.circular(6),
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
    );
  }
}

class _MemberTable extends ConsumerWidget {
  const _MemberTable({required this.stats, required this.group});

  final Stats stats;
  final Group group;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final info = ref.watch(configValueProvider).currency(stats.currency);
    final meId = ref.watch(meProvider)?.id;
    final text = Theme.of(context).textTheme;
    if (stats.byMember.isEmpty) return const SizedBox.shrink();
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('Who paid, whose share', style: text.titleMedium),
            const SizedBox(height: 8),
            for (final m in stats.byMember)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 6),
                child: _Figures(
                  name: m.userId == meId
                      ? 'You'
                      : group.member(m.userId)?.displayName ?? 'Someone',
                  figures: [
                    Text('paid ${Money.format(m.paid, info, compact: true)}'),
                    Text(
                      'share ${Money.format(m.owed, info, compact: true)}',
                      style: TextStyle(
                        color: Theme.of(context).colorScheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                ),
              ),
          ],
        ),
      ),
    );
  }
}

/// A name with its figures at the end of the line, or below it when they do
/// not fit beside it.
class _Figures extends StatelessWidget {
  const _Figures({required this.name, required this.figures});

  final String name;
  final List<Widget> figures;

  @override
  Widget build(BuildContext context) => SizedBox(
    width: double.infinity,
    child: Wrap(
      alignment: WrapAlignment.spaceBetween,
      spacing: 12,
      children: [
        Text(name),
        Wrap(spacing: 12, children: figures),
      ],
    ),
  );
}
