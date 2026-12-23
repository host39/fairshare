import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'package:fairshare/app/app.dart';
import 'package:fairshare/app/router.dart';
import 'package:fairshare/core/auth/local_store.dart';
import 'package:fairshare/core/auth/session.dart';
import 'package:fairshare/core/routes.dart';
import 'package:fairshare/features/expenses/data/providers.dart';
import 'package:fairshare/features/expenses/domain/expense.dart';
import 'package:fairshare/features/groups/data/providers.dart';
import 'package:fairshare/features/groups/domain/group.dart';
import 'package:fairshare/features/receipts/presentation/ai_quick_add_sheet.dart';

import '../helpers.dart';

/// The real font: the one tests use by default is far wider.
Future<void> _loadInter() async {
  final loader = FontLoader('packages/fairshare/Inter');
  for (final weight in ['Regular', 'Medium', 'SemiBold', 'Bold']) {
    final bytes = File('assets/fonts/Inter-$weight.ttf').readAsBytesSync();
    loader.addFont(Future.value(ByteData.sublistView(bytes)));
  }
  await loader.load();
}

void main() {
  setUpAll(_loadInter);

  testWidgets('nothing overflows on a small phone with large text', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(360, 640);
    tester.view.devicePixelRatio = 1;
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.view.reset);
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);

    final overflows = <String>{};
    var screen = 'welcome';
    final report = FlutterError.onError;
    FlutterError.onError = (details) {
      if (!details.exceptionAsString().contains('overflowed')) {
        return report?.call(details);
      }
      final widget = RegExp(r'(\w+):file:\S*/(\w+\.dart:\d+)')
          .firstMatch(details.toString());
      overflows.add(
        '$screen: ${details.exceptionAsString().split('\n').first} '
        '${widget?[1]} ${widget?[2]}',
      );
    };

    Future<void> show(String name, Future<void> Function() open) async {
      screen = name;
      await open();
      await settle(tester);
      final list = find.byType(Scrollable).hitTestable();
      if (list.evaluate().isEmpty) return;
      for (var i = 0; i < 6; i++) {
        await tester.drag(
          list.first,
          const Offset(0, -400),
          warnIfMissed: false,
        );
        await settle(tester);
      }
    }

    await tester.pumpWidget(
      ProviderScope(
        retry: (_, _) => null,
        overrides: [
          localStoreProvider.overrideWithValue(MemoryLocalStore()),
          memoryDatabase(),
        ],
        child: const FairshareApp(),
      ),
    );
    await settle(tester);
    final container = ProviderScope.containerOf(
      tester.element(find.byType(FairshareApp)),
    );
    final router = container.read(routerProvider);
    Future<void> visit(String route) =>
        show(route, () async => router.go(route));

    await visit(Routes.login);
    await visit(Routes.welcome);
    await visit(Routes.welcomeLocal);
    await tester.enterText(find.byKey(const Key('local-name')), 'Ada Lovelace');
    await tester.ensureVisible(find.byKey(const Key('local-start')));
    await tester.tap(find.byKey(const Key('local-start')));
    await settle(tester);

    final group = await pumpFuture(
      tester,
      container
          .read(groupsRepositoryProvider)
          .create(
            const GroupInput(
              name: 'Weekend in the mountains with everyone',
              members: [
                MemberInput(name: 'Alexandria Montgomery-Fitzgerald'),
                MemberInput(name: 'Sam'),
              ],
            ),
          ),
    );
    final me = container.read(meProvider)!.id;
    final people = [for (final m in group.members) m.id];
    final expense = await pumpFuture(
      tester,
      container
          .read(expensesRepositoryProvider)
          .create(
            ExpenseInput(
              groupId: group.id,
              description: 'Groceries for the whole long weekend',
              currency: 'USD',
              total: 123456789,
              category: 'food.groceries',
              date: '2026-12-01',

              payers: [Payer(userId: me, amount: 123456789)],
              splits: [for (final id in people) SplitEntry(userId: id)],
            ),
          ),
    );
    final friend = people.firstWhere((id) => id != me);

    for (final route in [
      Routes.home,
      Routes.groups,
      Routes.group(group.id),
      Routes.groupSettings(group.id),
      Routes.friends,
      Routes.friend(friend),
      Routes.activity,
      Routes.account,
      Routes.categories,
      Routes.expense(expense.id),
      Routes.editExpense(expense.id),
      '${Routes.newExpense}?groupId=${group.id}',
      Routes.settle,
    ]) {
      await visit(route);
    }
    for (final tab in ['Balances', 'Stats']) {
      router.go(Routes.group(group.id));
      await settle(tester);
      await show(tab, () => tester.tap(find.text(tab)));
    }

    router.go(Routes.home);
    await settle(tester);
    tester.view.viewInsets = const FakeViewPadding(bottom: 260);
    await show(
      'quick add',
      () async => unawaited(
        showAiQuickAddSheet(
          tester.element(find.byType(Scaffold).first),
          groupId: group.id,
        ),
      ),
    );

    FlutterError.onError = report;
    expect(overflows, isEmpty);
  });
}
