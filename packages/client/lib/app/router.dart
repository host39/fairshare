import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/features/admin/presentation/admin_screen.dart';
import 'package:splitspends/core/routes.dart';
import 'package:splitspends/features/expenses/presentation/route_args.dart';
import 'package:splitspends/app/shell.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/sealed/providers.dart';
import 'package:splitspends/core/widgets/layout.dart';
import 'package:splitspends/features/account/presentation/account_screen.dart';
import 'package:splitspends/features/account/presentation/tokens_screen.dart';
import 'package:splitspends/features/categories/presentation/manage_categories_screen.dart';
import 'package:splitspends/features/activity/presentation/activity_screen.dart';
import 'package:splitspends/features/auth/domain/auth_repository.dart';
import 'package:splitspends/features/auth/presentation/local_setup_screen.dart';
import 'package:splitspends/features/auth/presentation/login_screen.dart';
import 'package:splitspends/features/auth/presentation/otp_screen.dart';
import 'package:splitspends/features/auth/presentation/splash_screen.dart';
import 'package:splitspends/features/auth/presentation/welcome_screen.dart';
import 'package:splitspends/features/dashboard/presentation/dashboard_screen.dart';
import 'package:splitspends/features/encryption/presentation/encryption_screen.dart';
import 'package:splitspends/features/encryption/presentation/unlock_screen.dart';
import 'package:splitspends/features/expenses/presentation/detail/expense_detail_screen.dart';
import 'package:splitspends/features/expenses/presentation/editor/expense_editor_screen.dart';
import 'package:splitspends/features/expenses/presentation/settle/settle_screen.dart';
import 'package:splitspends/features/friends/presentation/friend_detail_screen.dart';
import 'package:splitspends/features/friends/presentation/friends_screen.dart';
import 'package:splitspends/features/groups/presentation/detail/group_detail_screen.dart';
import 'package:splitspends/features/groups/presentation/group_settings_screen.dart';
import 'package:splitspends/features/groups/presentation/groups_screen.dart';
import 'package:splitspends/features/invites/domain/invite.dart';
import 'package:splitspends/features/invites/presentation/join_screen.dart';
import 'package:splitspends/features/invites/presentation/providers.dart';
import 'package:splitspends/features/receipts/presentation/scan_receipt_screen.dart';
import 'package:splitspends/features/sync/presentation/import_screen.dart';

final _rootKey = GlobalKey<NavigatorState>(debugLabel: 'root');

final routerProvider = Provider<GoRouter>((ref) {
  final refresh = ValueNotifier(0);
  ref.listen(sessionProvider, (_, _) => refresh.value++);
  ref.listen(lockedProvider, (_, _) => refresh.value++);
  ref.onDispose(refresh.dispose);

  return GoRouter(
    navigatorKey: _rootKey,
    initialLocation: Routes.home,
    refreshListenable: refresh,
    redirect: (context, state) {
      final session = ref.read(sessionProvider);
      final path = state.matchedLocation;
      if (!session.hasValue) {
        // Remember deep links while the session loads.
        if (path == Routes.splash) return null;
        return '${Routes.splash}?from=${Uri.encodeQueryComponent(state.uri.toString())}';
      }
      final onboarding =
          path.startsWith(Routes.welcome) ||
          path.startsWith(Routes.login) ||
          path == Routes.signIn;
      // Invite links open for everyone; the screen explains what to do.
      final joining = path.startsWith('${Routes.joinPrefix}/');
      if (!session.requireValue.isReady) {
        return onboarding || joining ? null : Routes.welcome;
      }
      // On-device users may sign in to a server to sync (and import).
      if ((path.startsWith(Routes.login) || path == Routes.signIn) &&
          session.requireValue.isLocal) {
        return null;
      }
      if (onboarding) {
        // Back to the invite that sent the user through sign-in.
        final pending = ref.read(pendingInviteProvider);
        return pending == null
            ? Routes.home
            : Routes.join(
                pending.token,
                server: pending.server,
                manager: pending.manager,
                code: pending.code,
              );
      }
      final from = state.uri.queryParameters['from'];
      final back = from == null || from.startsWith(Routes.splash)
          ? Routes.home
          : from;
      if (ref.read(lockedProvider)) {
        if (path == Routes.unlock) return null;
        final next = path == Routes.splash ? back : state.uri.toString();
        return '${Routes.unlock}?from=${Uri.encodeQueryComponent(next)}';
      }
      return path == Routes.splash || path == Routes.unlock ? back : null;
    },
    routes: [
      GoRoute(
        path: Routes.splash,
        builder: (context, state) => const SplashScreen(),
      ),
      GoRoute(
        path: Routes.welcome,
        pageBuilder: (context, state) => _fade(state, const WelcomeScreen()),
        routes: [
          GoRoute(
            path: 'local',
            builder: (context, state) => const LocalSetupScreen(),
          ),
        ],
      ),
      GoRoute(
        path: Routes.login,
        pageBuilder: (context, state) => _fade(state, const LoginScreen()),
        routes: [
          GoRoute(
            path: 'import',
            builder: (context, state) => state.extra is LoginResult
                ? ImportScreen(login: state.extra! as LoginResult)
                : const LoginScreen(),
          ),
          GoRoute(
            path: 'verify',
            pageBuilder: (context, state) => _fade(
              state,
              OtpScreen(email: state.uri.queryParameters['email'] ?? ''),
            ),
          ),
        ],
      ),
      GoRoute(
        path: Routes.unlock,
        pageBuilder: (context, state) => _fade(state, const UnlockScreen()),
      ),
      GoRoute(
        path: Routes.signIn,
        builder: (context, state) {
          final link = Uri.splitQueryString(state.uri.fragment)['token'];
          return link == null
              ? const LoginScreen()
              : OtpScreen.link(link: link);
        },
      ),
      StatefulShellRoute(
        navigatorContainerBuilder: _branches,
        builder: (context, state, shell) =>
            AppShell(shell: shell, state: state),
        branches: [
          StatefulShellBranch(
            routes: [
              GoRoute(
                path: Routes.home,
                builder: (context, state) => const DashboardScreen(),
              ),
            ],
          ),
          StatefulShellBranch(
            routes: [
              GoRoute(
                path: Routes.groups,
                builder: (context, state) => const GroupsScreen(),
                routes: [
                  GoRoute(
                    path: ':groupId',
                    pageBuilder: (context, state) {
                      final id = state.pathParameters['groupId']!;
                      return isWide(context)
                          ? NoTransitionPage(
                              key: state.pageKey,
                              child: GroupsScreen(selectedId: id),
                            )
                          : MaterialPage(
                              key: state.pageKey,
                              child: GroupDetailScreen(groupId: id),
                            );
                    },
                    routes: [
                      GoRoute(
                        path: 'settings',
                        builder: (context, state) => GroupSettingsScreen(
                          groupId: state.pathParameters['groupId']!,
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ],
          ),
          StatefulShellBranch(
            routes: [
              GoRoute(
                path: Routes.friends,
                builder: (context, state) => const FriendsScreen(),
                routes: [
                  GoRoute(
                    path: ':userId',
                    pageBuilder: (context, state) {
                      final id = state.pathParameters['userId']!;
                      return isWide(context)
                          ? NoTransitionPage(
                              key: state.pageKey,
                              child: FriendsScreen(selectedId: id),
                            )
                          : MaterialPage(
                              key: state.pageKey,
                              child: FriendDetailScreen(userId: id),
                            );
                    },
                  ),
                ],
              ),
            ],
          ),
          StatefulShellBranch(
            routes: [
              GoRoute(
                path: Routes.activity,
                builder: (context, state) => const ActivityScreen(),
              ),
            ],
          ),
          StatefulShellBranch(
            routes: [
              GoRoute(
                path: Routes.account,
                builder: (context, state) => const AccountScreen(),
                routes: [
                  GoRoute(
                    path: 'tokens',
                    builder: (context, state) => const TokensScreen(),
                  ),
                  GoRoute(
                    path: 'categories',
                    builder: (context, state) => const ManageCategoriesScreen(),
                  ),
                  GoRoute(
                    path: 'encryption',
                    builder: (context, state) => const EncryptionScreen(),
                  ),
                  GoRoute(
                    path: 'admin',
                    builder: (context, state) => const AdminScreen(),
                  ),
                ],
              ),
            ],
          ),
        ],
      ),
      GoRoute(
        parentNavigatorKey: _rootKey,
        path: Routes.newExpense,
        pageBuilder: (context, state) => MaterialPage(
          key: state.pageKey,
          fullscreenDialog: true,
          child: ExpenseEditorScreen(
            args: state.extra is ExpenseEditorArgs
                ? state.extra! as ExpenseEditorArgs
                : ExpenseEditorArgs(
                    groupId: state.uri.queryParameters['groupId'],
                    friendId: state.uri.queryParameters['friendId'],
                  ),
          ),
        ),
      ),
      GoRoute(
        parentNavigatorKey: _rootKey,
        path: '/expenses/:expenseId',
        builder: (context, state) =>
            ExpenseDetailScreen(expenseId: state.pathParameters['expenseId']!),
        routes: [
          GoRoute(
            parentNavigatorKey: _rootKey,
            path: 'edit',
            pageBuilder: (context, state) => MaterialPage(
              key: state.pageKey,
              fullscreenDialog: true,
              child: ExpenseEditorScreen(
                args: state.extra is ExpenseEditorArgs
                    ? state.extra! as ExpenseEditorArgs
                    : const ExpenseEditorArgs(),
                expenseId: state.pathParameters['expenseId'],
              ),
            ),
          ),
        ],
      ),
      GoRoute(
        parentNavigatorKey: _rootKey,
        path: Routes.settle,
        pageBuilder: (context, state) => MaterialPage(
          key: state.pageKey,
          fullscreenDialog: true,
          child: SettleScreen(
            args: state.extra is SettleArgs
                ? state.extra! as SettleArgs
                : SettleArgs(groupId: state.uri.queryParameters['groupId']),
          ),
        ),
      ),
      GoRoute(
        parentNavigatorKey: _rootKey,
        path: '${Routes.joinPrefix}/:token',
        builder: (context, state) {
          final (:manager, :code) = JoinLink.encrypted(state.uri.fragment);
          return JoinScreen(
            token: state.pathParameters['token']!,
            server: state.uri.queryParameters['server'],
            manager: manager,
            code: code,
          );
        },
      ),
      GoRoute(
        parentNavigatorKey: _rootKey,
        path: Routes.scan,
        pageBuilder: (context, state) => MaterialPage(
          key: state.pageKey,
          fullscreenDialog: true,
          child: ScanReceiptScreen(
            groupId: state.uri.queryParameters['groupId'],
          ),
        ),
      ),
    ],
  );
});

CustomTransitionPage<void> _fade(GoRouterState state, Widget child) =>
    CustomTransitionPage(
      key: state.pageKey,
      child: child,
      transitionsBuilder: (context, animation, secondary, child) =>
          FadeTransition(opacity: animation, child: child),
    );

/// The tabs kept in an indexed stack, like [StatefulShellRoute.indexedStack].
/// Hidden tabs also leave hero flights, since a group or friend shown on two
/// tabs (the dashboard and the groups list) would otherwise put two heroes
/// with one tag under a screen pushed over the shell.
Widget _branches(
  BuildContext context,
  StatefulNavigationShell shell,
  List<Widget> children,
) => IndexedStack(
  index: shell.currentIndex,
  children: [
    for (final (i, child) in children.indexed)
      Offstage(
        offstage: i != shell.currentIndex,
        child: TickerMode(
          enabled: i == shell.currentIndex,
          child: HeroMode(enabled: i == shell.currentIndex, child: child),
        ),
      ),
  ],
);
