import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/features/admin/data/providers.dart';
import 'package:splitspends/core/theme/theme.dart';
import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/auth/local_store.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/models/user.dart';
import 'package:splitspends/features/admin/domain/admin.dart';
import 'package:splitspends/features/admin/presentation/admin_screen.dart';

import '../helpers.dart';

/// Signed in as Ada (u1) with [role].
class _Session extends SessionController {
  _Session(this.role);

  final String role;

  @override
  Future<Session> build() async => Session(
    mode: AppMode.connected,
    serverUrl: 'http://splitspends.test',
    token: 'tok',
    me: Me(id: 'u1', email: 'ada@example.com', name: 'Ada', role: role),
  );
}

class FakeAdmin implements AdminRepository {
  final calls = <String>[];
  var settings = const SignupSettings(mode: SignupMode.invite);
  final pending = [
    SignupRequest(
      id: 'r1',
      email: 'dan@else.org',
      name: 'Dan',
      status: 'pending',
      requestedAt: DateTime.utc(2026, 11, 24),
    ),
  ];

  @override
  Future<SignupSettings> signup() async => settings;

  @override
  Future<SignupSettings> saveSignup(SignupSettings s) async {
    calls.add('save ${s.toJson()['mode']} ${s.allowed.join(',')}');
    return settings = s;
  }

  @override
  Future<List<SignupRequest>> requests({String status = 'pending'}) async =>
      status == 'pending' ? pending : const [];

  /// Thrown by every change instead of making it.
  ApiError? refusal;

  /// When set, approvals wait for it before answering.
  Completer<void>? hold;

  @override
  Future<SignupRequest> approve(String id) async {
    calls.add('approve $id');
    await hold?.future;
    if (refusal != null) throw refusal!;
    pending.clear();
    return SignupRequest(
      id: id,
      email: 'dan@else.org',
      name: 'Dan',
      status: 'approved',
      requestedAt: DateTime.utc(2026, 11, 24),
    );
  }

  @override
  Future<SignupRequest> decline(String id) async => throw UnimplementedError();

  List<Account> people = const [
    Account(
      id: 'a1',
      name: 'Ada',
      email: 'ada@example.com',
      role: 'administrator',
    ),
    Account(id: 'a2', name: 'Ben', email: 'ben@example.com', role: 'user'),
    Account(
      id: 'a3',
      name: 'Cy',
      email: 'cy@else.org',
      role: 'user',
      status: AccountStatus.disabled,
    ),
  ];

  @override
  Future<List<Account>> accounts() async => people;

  @override
  Future<Account> setRole(String id, String role) async {
    calls.add('role $id $role');
    if (refusal != null) throw refusal!;
    final account = people.firstWhere((a) => a.id == id);
    return Account(
      id: id,
      name: account.name,
      email: account.email,
      role: role,
    );
  }

  @override
  Future<Account> setDisabled(String id, {required bool disabled}) async {
    calls.add('${disabled ? 'disable' : 'enable'} $id');
    return people.firstWhere((a) => a.id == id);
  }
}

Future<FakeAdmin> pump(
  WidgetTester tester,
  String role, {
  FakeAdmin? admin,
}) async {
  tester.view.physicalSize = const Size(420, 1000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final fake = admin ?? FakeAdmin();
  await tester.pumpWidget(
    ProviderScope(
      overrides: [
        memoryDatabase(),
        localStoreProvider.overrideWithValue(MemoryLocalStore()),
        sessionProvider.overrideWith(() => _Session(role)),
        adminRepositoryProvider.overrideWithValue(fake),
      ],
      child: MaterialApp(theme: AppTheme.light(), home: const AdminScreen()),
    ),
  );
  await tester.pumpAndSettle();
  return fake;
}

void main() {
  testWidgets('managers only see approvals and can approve', (tester) async {
    final fake = await pump(tester, 'manager');
    expect(find.text('Approvals'), findsOneWidget);
    expect(find.text('Sign-up'), findsNothing);
    expect(find.text('Dan'), findsOneWidget);
    await tester.tap(find.text('Approve'));
    await tester.pumpAndSettle();
    expect(fake.calls, ['approve r1']);
    expect(find.text('Nobody is waiting'), findsOneWidget);
  });

  testWidgets('administrators change the mode and the allowed list', (
    tester,
  ) async {
    final fake = await pump(tester, 'administrator');
    expect(find.text('Administration'), findsOneWidget);
    await tester.tap(find.text('Sign-up'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('mode-approval')));
    await tester.enterText(
      find.byKey(const Key('allowed-entry')),
      '@Family.com',
    );
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pumpAndSettle();
    expect(find.text('@family.com'), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('save-signup')));
    await tester.tap(find.byKey(const Key('save-signup')));
    await tester.pumpAndSettle();
    expect(fake.calls, ['save approval @family.com']);
  });

  testWidgets('a sign-up mode this app does not know is kept', (tester) async {
    final admin = FakeAdmin()
      ..settings = SignupSettings.fromJson({
        'mode': 'future',
        'allowed': <String>[],
      });
    final fake = await pump(tester, 'administrator', admin: admin);
    // Room for the notice above the modes and the Save button below.
    tester.view.physicalSize = const Size(420, 1400);
    await tester.tap(find.text('Sign-up'));
    await tester.pumpAndSettle();

    expect(find.textContaining('does not know'), findsOneWidget);
    for (final m in SignupMode.values) {
      final tile = tester.widget<RadioListTile<SignupMode>>(
        find.byKey(Key('mode-${m.name}')),
      );
      // ignore: deprecated_member_use
      expect(tile.groupValue, isNull, reason: m.name);
    }

    await tester.enterText(
      find.byKey(const Key('allowed-entry')),
      'ben@example.com',
    );
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pumpAndSettle();
    expect(find.text('ben@example.com'), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('save-signup')));
    await tester.tap(find.byKey(const Key('save-signup')));
    await tester.pumpAndSettle();
    expect(fake.calls, ['save future ben@example.com']);
  });

  testWidgets('administrators change roles', (tester) async {
    final fake = await pump(tester, 'administrator');
    await tester.tap(find.text('People'));
    await tester.pumpAndSettle();
    expect(find.text('Admin'), findsOneWidget);
    await tester.tap(find.text('Ben'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Manager (approves people)'));
    await tester.pumpAndSettle();
    expect(fake.calls, ['role a2 manager']);
  });

  testWidgets('administrators disable an account after confirming', (
    tester,
  ) async {
    final fake = await pump(tester, 'administrator');
    await tester.tap(find.text('People'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Ben'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Disable account'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('confirm-disable')));
    await tester.pumpAndSettle();
    expect(fake.calls, ['disable a2']);
    expect(find.text('Ben is disabled'), findsOneWidget);
  });

  testWidgets('the account list filters by name, email and state', (
    tester,
  ) async {
    await pump(tester, 'administrator');
    await tester.tap(find.text('People'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Disabled'));
    await tester.pumpAndSettle();
    expect(find.text('Cy'), findsOneWidget);
    expect(find.text('Ben'), findsNothing);

    await tester.tap(find.text('All'));
    await tester.enterText(find.byType(TextField), 'BEN@');
    await tester.pumpAndSettle();
    expect(find.text('Ben'), findsOneWidget);
    expect(find.text('Cy'), findsNothing);
  });

  testWidgets('a refused action shows the server message', (tester) async {
    final admin = FakeAdmin()
      ..refusal = const ApiError(
        status: 403,
        code: 'FORBIDDEN',
        message: 'Only administrators and managers can do this.',
        hasEnvelope: true,
      );
    final fake = await pump(tester, 'manager', admin: admin);
    await tester.tap(find.text('Approve'));
    await tester.pumpAndSettle();
    expect(fake.calls, ['approve r1']);
    expect(
      find.descendant(
        of: find.byType(SnackBar),
        matching: find.text('Only administrators and managers can do this.'),
      ),
      findsOneWidget,
    );
    expect(find.byKey(const Key('request-dan@else.org')), findsOneWidget);
  });

  testWidgets('approve ignores a second tap while busy', (tester) async {
    final hold = Completer<void>();
    final fake = await pump(tester, 'manager', admin: FakeAdmin()..hold = hold);
    await tester.tap(find.text('Approve'));
    await tester.pump();
    await tester.tap(find.text('Approve'));
    await tester.pump();
    hold.complete();
    await tester.pumpAndSettle();
    expect(fake.calls, ['approve r1']);
    expect(find.text('Nobody is waiting'), findsOneWidget);
  });

  testWidgets('stepping down leaves Administration', (tester) async {
    final fake = await pump(tester, 'administrator');
    await tester.tap(find.text('People'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Ada'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('User'));
    await tester.pumpAndSettle();
    expect(fake.calls, ['role a1 user']);
    expect(find.text('Not available'), findsOneWidget);
  });

  testWidgets('everyone else sees nothing', (tester) async {
    await pump(tester, 'user');
    expect(find.text('Not available'), findsOneWidget);
  });
}
