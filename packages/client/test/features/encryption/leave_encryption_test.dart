import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'package:fairshare/core/sealed/providers.dart';
import 'package:fairshare/features/encryption/presentation/unlock_screen.dart';

class _Account implements SealedAccount {
  int left = 0;

  @override
  Future<int> waiting() async => 2;

  @override
  Future<void> leave() async => left++;

  @override
  Object? noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  testWidgets('only the person ends encryption, also with a proof', (
    tester,
  ) async {
    final account = _Account();
    await tester.pumpWidget(
      ProviderScope(
        overrides: [sealedAccountProvider.overrideWithValue(account)],
        child: MaterialApp(
          home: Builder(
            builder: (context) => TextButton(
              onPressed: () => leaveEncryption(context, isSigned: true),
              child: const Text('Ask'),
            ),
          ),
        ),
      ),
    );
    Future<void> answer(String text) async {
      await tester.tap(find.text('Ask'));
      await tester.pumpAndSettle();
      expect(find.textContaining('kept from a time'), findsOneWidget);
      expect(find.textContaining('lost: 2.'), findsOneWidget);
      await tester.tap(find.text(text));
      await tester.pumpAndSettle();
    }

    await answer('Cancel');
    expect(account.left, 0);
    await answer('I turned it off');
    expect(account.left, 1);
  });
}
