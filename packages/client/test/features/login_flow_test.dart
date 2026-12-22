import 'dart:async';
import 'dart:convert';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sembast/sembast.dart';

import 'package:splitspends/app/app.dart';
import 'package:splitspends/core/routes.dart';
import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/auth/local_store.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/features/auth/data/providers.dart';
import 'package:splitspends/features/auth/domain/auth_repository.dart';

import '../fake_auth.dart';
import '../helpers.dart';

/// A device whose secure storage refuses to keep the session token.
class _BrokenTokenStore extends MemoryLocalStore {
  @override
  Future<void> writeToken(String? token) async =>
      throw StateError('keystore unavailable');
}

/// A device whose database refuses to keep the on-device profile.
class _FailingLocalSession extends SessionController {
  @override
  Future<void> useLocally({
    required String name,
    String currency = 'USD',
  }) async => throw StateError('database unavailable');
}

/// Pumps the app on the email step of "Connect to a server", first
/// starting on-device mode as [local] when given.
Future<void> _openLogin(
  WidgetTester tester,
  FakeAuth auth, {
  MemoryLocalStore? store,
  String? local,
}) async {
  tester.view.physicalSize = const Size(420, 900);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    ProviderScope(
      retry: (_, _) => null,
      overrides: [
        localStoreProvider.overrideWithValue(store ?? MemoryLocalStore()),
        memoryDatabase(),
        authRepositoryProvider.overrideWithValue(auth),
        httpClientProvider.overrideWithValue(_api()),
      ],
      child: const SplitSpendsApp(),
    ),
  );
  await tester.pumpAndSettle();
  if (local != null) {
    await tester.tap(find.text('Start'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('local-name')), local);
    await tester.tap(find.byKey(const Key('local-start')));
    await tester.pumpAndSettle();
    unawaited(
      GoRouter.of(tester.element(find.byType(Scaffold).first))
          .push(Routes.login),
    );
    await tester.pumpAndSettle();
    return;
  }
  await tester.ensureVisible(find.text('Connect'));
  await tester.tap(find.text('Connect'));
  await tester.pumpAndSettle();
}

/// Minimal API for the dashboard after login.
http.Client _api() => MockClient((request) async {
  final path = request.url.path;
  Object body;
  if (path.endsWith('/me/balances')) {
    body = {
      'data': {
        'balances': [
          {'currency': 'EUR', 'amount': 1250},
        ],
        'owed': [
          {'currency': 'EUR', 'amount': 1250},
        ],
        'owing': <Object>[],
      },
    };
  } else if (path.endsWith('/config')) {
    body = {
      'data': {
        'appName': 'SplitSpends',
        'aiEnabled': false,
        'signupMode': 'open',
        'currencies': [
          {'code': 'EUR', 'name': 'Euro', 'symbol': '€', 'exponent': 2},
        ],
        'categories': <Object>[],
      },
    };
  } else {
    body = {'items': <Object>[], 'total': 0};
  }
  return http.Response(
    jsonEncode(body),
    200,
    headers: {'content-type': 'application/json'},
  );
});

void main() {
  testWidgets('welcome → connect → email → code → name → dashboard', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(420, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);

    final auth = FakeAuth();
    final store = MemoryLocalStore();
    await tester.pumpWidget(
      ProviderScope(
        retry: (_, _) => null,
        overrides: [
          localStoreProvider.overrideWithValue(store),
          memoryDatabase(),
          authRepositoryProvider.overrideWithValue(auth),
          httpClientProvider.overrideWithValue(_api()),
        ],
        child: const SplitSpendsApp(),
      ),
    );
    await tester.pumpAndSettle();

    // Welcome: two equal choices; pick "Connect to a server".
    expect(find.text('Use on this device'), findsOneWidget);
    expect(find.text('Connect to a server'), findsOneWidget);
    await tester.ensureVisible(find.text('Connect'));
    await tester.tap(find.text('Connect'));
    await tester.pumpAndSettle();

    // Step 1: server + email (mobile has no default server).
    expect(find.byKey(const Key('login-email')), findsOneWidget);
    await tester.enterText(
      find.byKey(const Key('login-server')),
      'http://splitspends.test',
    );
    await tester.enterText(
      find.byKey(const Key('login-email')),
      'Ada@Example.com',
    );
    await tester.tap(find.byKey(const Key('login-continue')));
    await tester.pumpAndSettle();
    expect(auth.requested, ['http://splitspends.test|ada@example.com']);
    expect(store.serverUrl, 'http://splitspends.test');

    // Step 2: a wrong code shows an error, the right one moves on.
    expect(find.text('Check your inbox'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('otp-field')), 'WRONG222');
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.text('That code is not valid.'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('otp-field')), 'abcd-2345');
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));

    // Step 3: new account picks a name.
    expect(find.text('Welcome aboard'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('name-field')), 'Ada');
    await tester.tap(find.text('Get started'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));
    await tester.pump(const Duration(milliseconds: 500));

    expect(auth.named, 'Ada');
    expect(store.token, 'tok');
    expect(find.textContaining('Ada'), findsWidgets);
    expect(find.text('You are owed'), findsOneWidget);
    expect(find.text('€12.50'), findsWidgets);
    expect(store.appMode, 'connected');
  });

  testWidgets('welcome → use on this device needs no account', (tester) async {
    tester.view.physicalSize = const Size(420, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);

    final auth = FakeAuth();
    final store = MemoryLocalStore();
    await tester.pumpWidget(
      ProviderScope(
        retry: (_, _) => null,
        overrides: [
          localStoreProvider.overrideWithValue(store),
          memoryDatabase(),
          authRepositoryProvider.overrideWithValue(auth),
          httpClientProvider.overrideWithValue(_api()),
        ],
        child: const SplitSpendsApp(),
      ),
    );
    await tester.pumpAndSettle();

    await tester.tap(find.text('Start'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('local-name')), 'Grace');
    await tester.tap(find.byKey(const Key('local-start')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));

    expect(auth.requested, isEmpty);
    expect(store.appMode, 'local');
    expect(store.token, isNull);
    final container = ProviderScope.containerOf(
      tester.element(find.byType(SplitSpendsApp)),
    );
    final db = await pumpFuture(
      tester,
      container.read(databaseProvider.future),
    );
    final profile = await pumpFuture(
      tester,
      Stores.meta.record('profile').get(db),
    );
    expect((profile! as Map)['name'], 'Grace');
    expect(find.text('Grace'), findsWidgets);
  });

  testWidgets('a new account from on-device mode keeps the name given there', (
    tester,
  ) async {
    final auth = FakeAuth();
    final store = MemoryLocalStore();
    await _openLogin(tester, auth, store: store, local: 'Grace');

    await tester.enterText(
      find.byKey(const Key('login-server')),
      'http://splitspends.test',
    );
    await tester.enterText(
      find.byKey(const Key('login-email')),
      'grace@example.com',
    );
    await tester.tap(find.byKey(const Key('login-continue')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('otp-field')), 'abcd-2345');
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));
    await tester.pump(const Duration(milliseconds: 500));

    expect(find.text('Welcome aboard'), findsNothing);
    expect(auth.named, 'Grace');
    expect(store.token, 'tok');
    expect(store.appMode, 'connected');
  });

  testWidgets('approval mode: the code leads to a waiting screen', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(420, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final store = MemoryLocalStore();
    await tester.pumpWidget(
      ProviderScope(
        retry: (_, _) => null,
        overrides: [
          localStoreProvider.overrideWithValue(store),
          memoryDatabase(),
          authRepositoryProvider.overrideWithValue(
            FakeAuth(admission: const Waiting()),
          ),
          httpClientProvider.overrideWithValue(_api()),
        ],
        child: const SplitSpendsApp(),
      ),
    );
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.text('Connect'));
    await tester.tap(find.text('Connect'));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(const Key('login-server')),
      'http://splitspends.test',
    );
    await tester.enterText(
      find.byKey(const Key('login-email')),
      'dan@else.org',
    );
    await tester.tap(find.byKey(const Key('login-continue')));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(const Key('otp-field')),
      FakeAuth.newcomer,
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));

    expect(find.text('Waiting for approval'), findsOneWidget);
    expect(store.token, isNull);
    await tester.tap(find.text('Back to sign in'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('login-email')), findsOneWidget);
  });

  testWidgets('plain HTTP to a public server asks before sending a code', (
    tester,
  ) async {
    final auth = FakeAuth();
    await _openLogin(tester, auth);
    await tester.enterText(
      find.byKey(const Key('login-server')),
      'http://203.0.113.5:8080',
    );
    await tester.enterText(
      find.byKey(const Key('login-email')),
      'ada@example.com',
    );

    await tester.tap(find.byKey(const Key('login-continue')));
    await tester.pumpAndSettle();
    expect(find.text('This server is not encrypted'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(auth.requested, isEmpty);

    await tester.tap(find.byKey(const Key('login-continue')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Continue anyway'));
    await tester.pumpAndSettle();
    expect(auth.requested, ['http://203.0.113.5:8080|ada@example.com']);
  });

  testWidgets('a server address with an invalid port shows an error', (
    tester,
  ) async {
    final auth = FakeAuth();
    await _openLogin(tester, auth);
    await tester.enterText(
      find.byKey(const Key('login-server')),
      'https://split.test:80a',
    );
    await tester.enterText(
      find.byKey(const Key('login-email')),
      'ada@example.com',
    );
    await tester.tap(find.byKey(const Key('login-continue')));
    await tester.pumpAndSettle();

    expect(find.text('Enter a valid server address.'), findsOneWidget);
    expect(auth.requested, isEmpty);
  });

  testWidgets('a storage failure after a valid code is shown', (tester) async {
    final auth = FakeAuth();
    final store = _BrokenTokenStore();
    await _openLogin(tester, auth, store: store);
    await tester.enterText(
      find.byKey(const Key('login-server')),
      'http://splitspends.test',
    );
    await tester.enterText(
      find.byKey(const Key('login-email')),
      'ada@example.com',
    );
    await tester.tap(find.byKey(const Key('login-continue')));
    await tester.pumpAndSettle();

    await tester.enterText(find.byKey(const Key('otp-field')), FakeAuth.member);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));

    expect(find.text('Something went wrong.'), findsOneWidget);
    expect(find.text('Try again'), findsOneWidget);
    expect(store.token, isNull);
  });

  testWidgets('a failing on-device start shows an error and can be retried', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(420, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      ProviderScope(
        retry: (_, _) => null,
        overrides: [
          localStoreProvider.overrideWithValue(MemoryLocalStore()),
          memoryDatabase(),
          sessionProvider.overrideWith(_FailingLocalSession.new),
        ],
        child: const SplitSpendsApp(),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.text('Start'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('local-name')), 'Grace');
    await tester.tap(find.byKey(const Key('local-start')));
    await tester.pumpAndSettle();

    expect(find.text('Something went wrong.'), findsOneWidget);
    final start = tester.widget<FilledButton>(
      find.byKey(const Key('local-start')),
    );
    expect(start.onPressed, isNotNull);
  });

  testWidgets('resending sends one code however often it is tapped', (
    tester,
  ) async {
    final auth = FakeAuth(delay: const Duration(seconds: 1));
    await _openLogin(tester, auth);
    await tester.enterText(
      find.byKey(const Key('login-server')),
      'http://splitspends.test',
    );
    await tester.enterText(
      find.byKey(const Key('login-email')),
      'ada@example.com',
    );
    await tester.tap(find.byKey(const Key('login-continue')));
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpAndSettle();
    expect(auth.requested, hasLength(1));
    expect(find.text('Resend code'), findsNothing);
    expect(find.textContaining('Resend in'), findsOneWidget);

    await tester.pump(const Duration(seconds: 30));
    expect(find.text('Resend code'), findsOneWidget);
    final resend = tester.getCenter(find.text('Resend code'));
    for (var i = 0; i < 3; i++) {
      await tester.tapAt(resend);
      await tester.pump(const Duration(milliseconds: 30));
    }
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpAndSettle();

    expect(auth.requested, hasLength(2));
    expect(find.text('New code sent'), findsOneWidget);
    expect(find.textContaining('Resend in'), findsOneWidget);
  });

  Future<void> enterCode(WidgetTester tester, FakeAuth auth) async {
    await _openLogin(tester, auth);
    await tester.enterText(
      find.byKey(const Key('login-server')),
      'http://splitspends.test',
    );
    await tester.enterText(
      find.byKey(const Key('login-email')),
      'ada@example.com',
    );
    await tester.tap(find.byKey(const Key('login-continue')));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(const Key('otp-field')),
      FakeAuth.newcomer,
    );
    await tester.pumpAndSettle();
  }

  testWidgets('the first person sets the server up', (tester) async {
    final auth = FakeAuth(isNewServer: true);
    await enterCode(tester, auth);
    expect(find.text('Set up this server'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('setup-token')), 'wrong');
    await tester.tap(find.byKey(const Key('setup-continue')));
    await tester.pumpAndSettle();
    expect(find.text('The setup token is wrong.'), findsOneWidget);
    expect(auth.invites, isEmpty);

    await tester.enterText(find.byKey(const Key('setup-token')), 'right');
    await tester.tap(find.byKey(const Key('setup-continue')));
    await tester.pumpAndSettle();
    expect(auth.setupToken, 'right');
    expect(find.text('Welcome aboard'), findsOneWidget);
  });

  testWidgets('someone else on a new server just joins', (tester) async {
    await enterCode(tester, FakeAuth(isNewServer: true));
    await tester.tap(find.byKey(const Key('setup-skip')));
    await tester.pumpAndSettle();
    expect(find.text('Welcome aboard'), findsOneWidget);
  });

  testWidgets('people without an invitation read why', (tester) async {
    const refusal = ApiError(
      status: 403,
      message: 'This server does not take new people.',
      code: 'FORBIDDEN',
    );
    await enterCode(tester, FakeAuth(refusal: refusal));
    expect(find.text('You need an invitation'), findsOneWidget);
    expect(find.text(refusal.message), findsOneWidget);
  });

  testWidgets('a lost connection while joining keeps the code used', (
    tester,
  ) async {
    final auth = FakeAuth(refusal: const ApiError.network('Offline.'));
    await enterCode(tester, auth);
    expect(find.textContaining('Cannot reach the server'), findsOneWidget);
    auth.refusal = null;
    await tester.tap(find.text('Try again'));
    await tester.pumpAndSettle();
    expect(find.text('Welcome aboard'), findsOneWidget);
  });

  testWidgets('the link in the email signs in after a tap', (tester) async {
    final auth = FakeAuth();
    final store = MemoryLocalStore(serverUrl: 'http://splitspends.test');
    await _openLogin(tester, auth, store: store);
    GoRouter.of(tester.element(find.byType(Scaffold).first))
        .go('${Routes.signIn}#token=secret-1');
    await tester.pumpAndSettle();
    expect(auth.links, isEmpty);
    await tester.tap(find.byKey(const Key('link-sign-in')));
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 300));
    }
    expect(auth.links, ['secret-1']);
    expect(store.token, 'tok');
  });
}
