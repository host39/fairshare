import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;
import 'package:sembast/sembast.dart';
import 'package:uuid/uuid.dart';

import 'package:splitspends/core/api/api_client.dart';
import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/auth/local_store.dart';
import 'package:splitspends/core/auth/sealed_accounts.dart';
import 'package:splitspends/core/models/user.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/core/storage/local_ledger.dart';
import 'package:splitspends/core/storage/response_cache.dart';
import 'package:splitspends/core/sync/outbox.dart';
import 'package:splitspends/core/sync/reachability.dart';

/// How the app stores data.
enum AppMode {
  /// Not chosen yet: show the welcome screen.
  unset,

  /// No account; data stays on this device.
  local,

  /// Signed in to a SplitSpends server (sync, sharing, emails).
  connected,

  /// Signed in to an account with end-to-end encryption. Never stored: the
  /// account says so.
  encrypted;

  static AppMode parse(String? value) =>
      AppMode.values.where((m) => m.name == value).firstOrNull ?? AppMode.unset;
}

/// The current mode, server and signed-in (or on-device) user.
class Session {
  const Session({
    this.mode = AppMode.unset,
    this.serverUrl = '',
    this.token,
    this.me,
    this.userId,
  });

  final AppMode mode;
  final String serverUrl;
  final String? token;
  final Me? me;

  /// The signed-in account's id, known before [me] loads on an offline
  /// start.
  final String? userId;

  /// Who writes queued now belong to; null when not signed in.
  Owner? get owner => token == null
      ? null
      : (server: normalizeServerUrl(serverUrl), user: me?.id ?? userId);

  /// True when the main app can be shown.
  bool get isReady =>
      mode == AppMode.local || (mode == AppMode.connected && token != null);

  bool get isLocal => mode == AppMode.local;
  bool get isConnected => mode == AppMode.connected && token != null;

  /// The account whose records are encrypted, if it is.
  String? get encryptedAccount =>
      isConnected && (me?.encrypted ?? false) ? me!.id : null;

  AppMode get appMode => encryptedAccount == null ? mode : AppMode.encrypted;

  Session copyWith({AppMode? mode, String? serverUrl, Me? me}) => Session(
    mode: mode ?? this.mode,
    serverUrl: serverUrl ?? this.serverUrl,
    token: token,
    me: me ?? this.me,
    userId: userId,
  );
}

final localStoreProvider = Provider<LocalStore>((ref) => DeviceLocalStore());

/// Shared HTTP client; overridable in tests.
final httpClientProvider = Provider<http.Client>((ref) => http.Client());

/// The default server: the page origin on web (the backend serves the app),
/// nothing on mobile.
String defaultServerUrl() {
  // `--dart-define=SPLITSPENDS_URL=http://localhost:3000` points a dev build
  // at a separately running API (see `make web`).
  const configured = String.fromEnvironment('SPLITSPENDS_URL');
  if (configured.isNotEmpty) return configured;
  return kIsWeb ? Uri.base.origin : '';
}

/// The server that serves this app: the page origin on web, null for
/// installed apps, which can talk to any server. A provider so tests can
/// stand in for the web build.
final homeServerProvider = Provider<String?>(
  (ref) => kIsWeb ? defaultServerUrl() : null,
);

final sessionProvider = AsyncNotifierProvider<SessionController, Session>(
  SessionController.new,
);

class SessionController extends AsyncNotifier<Session> {
  LocalStore get _store => ref.read(localStoreProvider);

  @override
  Future<Session> build() async {
    final serverUrl = (await _store.readServerUrl()) ?? defaultServerUrl();
    final token = await _store.readToken();
    var mode = AppMode.parse(await _store.readAppMode());
    if (mode == AppMode.unset && token != null) mode = AppMode.connected;

    if (mode == AppMode.local) {
      return Session(
        mode: mode,
        serverUrl: serverUrl,
        me: await _localProfile(),
      );
    }
    if (mode != AppMode.connected || token == null || serverUrl.isEmpty) {
      return Session(mode: mode, serverUrl: serverUrl);
    }
    final client = _client(serverUrl, token);
    final db = await ref.read(databaseProvider.future);
    final account = await Stores.meta.record(_accountKey).get(db) as String?;
    try {
      final me = await _checked(
        await client.getData('/me', (d) => Me.fromJson(d as JsonMap)),
        serverUrl,
        signedIn: await Stores.meta.record(_signInKey).get(db) as String?,
      );
      final session = Session(
        mode: mode,
        serverUrl: serverUrl,
        token: token,
        me: me,
        userId: me.id,
      );
      if (account == null) {
        // The first start that knows the account: writes queued before it
        // was recorded were made with this same token.
        await _outbox(session).claim();
      }
      await _remember(serverUrl, me);
      return session;
    } on ApiError catch (error) {
      if (error.isUnauthorized) {
        // Queued writes stay with their account until it signs in again.
        await _store.writeToken(null);
        return Session(mode: mode, serverUrl: serverUrl);
      }
      // Offline: keep the session with the profile this device last saw,
      // so people can add expenses right away.
      final raw = await Stores.meta.record(_profileKey).get(db);
      final known = raw == null ? null : Me.fromJson(raw as JsonMap);
      ref.listen(reachabilityProvider, (was, now) {
        if (now && was == false) _reload();
      });
      return Session(
        mode: mode,
        serverUrl: serverUrl,
        token: token,
        me: known?.id == account ? known : null,
        userId: account,
      );
    }
  }

  /// The signed-in account's id (see [Session.userId]).
  static const _accountKey = 'account';

  /// The account that the token was given for ([Me.accountId]).
  static const _signInKey = 'signInAccount';

  /// The signed-in account's last known profile, for offline starts.
  static const _profileKey = 'accountProfile';

  /// Loads the profile an offline start did not have, once the server is
  /// reachable again.
  Future<void> _reload() async {
    final session = state.value;
    if (session == null || !session.isConnected || session.me != null) return;
    final Me me;
    try {
      me = await _checked(
        await _client(
          session.serverUrl,
          session.token!,
        ).getData('/me', (d) => Me.fromJson(d as JsonMap)),
        session.serverUrl,
        signedIn:
            await Stores.meta
                    .record(_signInKey)
                    .get(await ref.read(databaseProvider.future))
                as String?,
      );
    } on ApiError {
      return; // Tried again when the server is next reachable.
    }
    final now = state.value;
    if (now == null || now.token != session.token || now.me != null) return;
    final known = now.copyWith(me: me);
    if (now.userId == null) await _outbox(known).claim();
    await _remember(session.serverUrl, me);
    state = AsyncData(known);
  }

  /// [me], still encrypted when this device knows the account as encrypted
  /// and the server says otherwise. Only the unlock screen settles that, so
  /// a server cannot make the app send readable expenses. It cannot name
  /// another account than [signedIn] or [email] for that either.
  Future<Me> _checked(
    Me me,
    String serverUrl, {
    String? signedIn,
    String? email,
  }) async {
    final known = await SealedAccounts(_store)
        .contains(normalizeServerUrl(serverUrl), me);
    if ((signedIn != null && me.accountId != signedIn) ||
        (email != null &&
            me.email?.toLowerCase() != email.trim().toLowerCase()) ||
        (known && me.accountId == null)) {
      throw const ApiError(
        status: 0,
        code: 'ANOTHER_ACCOUNT',
        message:
            'The server answered for another account, so nothing was sent. '
            'Ask whoever runs the server.',
      );
    }
    return known && !me.encrypted ? me.sealed : me;
  }

  /// [me] as the server at [serverUrl] gave it to someone who signs in as
  /// [email], checked before anything is sent for them. A link does not say
  /// whose it is, so it only signs in to a readable account on a device
  /// that knows no encrypted one there.
  Future<Me> recognize(String serverUrl, Me me, {String? email}) async {
    final checked = await _checked(me, serverUrl, email: email);
    if (email == null &&
        !checked.encrypted &&
        await SealedAccounts(_store).any(normalizeServerUrl(serverUrl))) {
      throw const ApiError(
        status: 0,
        code: 'ANOTHER_ACCOUNT',
        message:
            'This link is for another account than the encrypted one on this '
            'device. To use it, go back and sign in with your email address '
            'and a code.',
      );
    }
    return checked;
  }

  /// Remembers on this device whether the signed-in account is encrypted.
  Future<void> noteEncryption({required bool on}) async {
    final session = _current;
    final me = session.me;
    if (me == null) return;
    final known = SealedAccounts(_store);
    final server = normalizeServerUrl(session.serverUrl);
    await (on ? known.add(server, me) : known.remove(server, me));
  }

  /// Loads the profile again after encryption was turned on or off.
  Future<void> refresh() async {
    final session = _current;
    if (!session.isConnected) return;
    await ref.read(responseCacheProvider).clear();
    final me = await _checked(
      await _client(
        session.serverUrl,
        session.token!,
      ).getData('/me', (d) => Me.fromJson(d as JsonMap)),
      session.serverUrl,
      signedIn: session.me?.accountId,
    );
    if (_current.token != session.token) return;
    await _remember(session.serverUrl, me);
    state = AsyncData(
      Session(
        mode: session.mode,
        serverUrl: session.serverUrl,
        token: session.token,
        me: me,
        userId: me.id,
      ),
    );
  }

  /// A client for loading the profile; it reads the cached copy offline.
  ApiClient _client(String serverUrl, String token) => ApiClient(
    serverUrl: serverUrl,
    token: token,
    httpClient: ref.read(httpClientProvider),
    cache: ref.read(responseCacheProvider),
  );

  /// Records [me] as the signed-in account and keeps its profile.
  Future<void> _remember(String serverUrl, Me me) async {
    final db = await ref.read(databaseProvider.future);
    await Stores.meta.record(_accountKey).put(db, me.id);
    final signIn = Stores.meta.record(_signInKey);
    await (me.accountId == null
        ? signIn.delete(db)
        : signIn.put(db, me.accountId));
    await Stores.meta.record(_profileKey).put(db, profileRecord(me));
    // Also when it was never unlocked here.
    if (me.encrypted) {
      await SealedAccounts(_store).add(normalizeServerUrl(serverUrl), me);
    }
  }

  Outbox _outbox(Session session) =>
      Outbox(() => ref.read(databaseProvider.future), owner: session.owner);

  /// Ends [session] on the server. Best effort.
  Future<void> _logout(Session session) async {
    if (session.token == null) return;
    final client = ApiClient(
      serverUrl: session.serverUrl,
      token: session.token,
      httpClient: ref.read(httpClientProvider),
    );
    try {
      await client.post('/api/auth/logout');
    } catch (_) {
      // It expires on its own.
    }
  }

  Session get _current => state.value ?? Session(serverUrl: defaultServerUrl());

  /// "Use on this device": no account, data stays local. Reuses an existing
  /// on-device profile so its data stays attached.
  Future<void> useLocally({
    required String name,
    String currency = 'USD',
  }) async {
    final existing = await _localProfile();
    final me =
        existing?.copyWith(name: name, defaultCurrency: currency) ??
        Me(id: const Uuid().v4(), name: name, defaultCurrency: currency);
    await _saveLocalProfile(me);
    await _store.writeAppMode(AppMode.local.name);
    state = AsyncData(
      Session(mode: AppMode.local, serverUrl: _current.serverUrl, me: me),
    );
  }

  Future<void> setServerUrl(String url) async {
    final normalized = normalizeServerUrl(url);
    await _store.writeServerUrl(normalized);
    state = AsyncData(_current.copyWith(serverUrl: normalized));
  }

  /// Completes "Connect to a server" after the emailed code is verified.
  /// Writes this account queued before its session ended are replayed;
  /// those of other accounts stay untouched (see [Outbox]).
  Future<void> signIn({required String token, required Me me}) async {
    me = await _checked(me, _current.serverUrl);
    await ref.read(responseCacheProvider).clear();
    await _remember(_current.serverUrl, me);
    await _store.writeToken(token);
    await _store.writeAppMode(AppMode.connected.name);
    state = AsyncData(
      Session(
        mode: AppMode.connected,
        serverUrl: _current.serverUrl,
        token: token,
        me: me,
        userId: me.id,
      ),
    );
  }

  /// Uses [token], from signing in again to the same account, instead of the
  /// one so far.
  Future<void> renew(String token) async {
    final session = _current;
    await _store.writeToken(token);
    state = AsyncData(
      Session(
        mode: session.mode,
        serverUrl: session.serverUrl,
        token: token,
        me: session.me,
        userId: session.userId,
      ),
    );
    await _logout(session);
  }

  /// Shows profile changes. The account repository saves them; in
  /// connected mode they are also kept for offline starts. A change for
  /// another account, such as a save answered after sign-out, is dropped.
  Future<void> updateMe(Me me) async {
    me = await _checked(me, _current.serverUrl);
    final now = _current.me;
    if (now?.id != me.id || now?.accountId != me.accountId) return;
    if (_current.isConnected) await _remember(_current.serverUrl, me);
    state = AsyncData(_current.copyWith(me: me));
  }

  /// Signs out of the server at the user's request and returns to the
  /// welcome screen, discarding the account's unsynced writes (the account
  /// screen warns about them first). On-device data is kept.
  Future<void> signOut() async {
    final session = _current;
    await _logout(session);
    await _store.writeToken(null);
    await _store.writeAppMode(null);
    try {
      await ref.read(responseCacheProvider).clear();
      await _outbox(session).clear();
      final db = await ref.read(databaseProvider.future);
      await Stores.meta.record(_profileKey).delete(db);
    } catch (_) {
      // Leftover writes stay bound to this account and are never sent for
      // anyone else; the cache is cleared again on the next sign-in.
    }
    state = AsyncData(Session(serverUrl: session.serverUrl));
  }

  /// The server no longer accepts [token] (it expired or was revoked):
  /// back to the welcome screen. Unlike [signOut], the account's unsynced
  /// writes are kept, so signing in to it again sends them.
  Future<void> expire(String token) async {
    final session = _current;
    if (session.token != token) return;
    state = AsyncData(Session(serverUrl: session.serverUrl));
    await _store.writeToken(null);
    await _store.writeAppMode(null);
    try {
      await ref.read(responseCacheProvider).clear();
    } catch (_) {
      // Cleared again on the next sign-in.
    }
  }

  /// Back to the welcome screen without touching stored data.
  Future<void> chooseAgain() async {
    await _store.writeAppMode(null);
    state = AsyncData(Session(serverUrl: _current.serverUrl));
  }

  Future<Me?> _localProfile() async {
    final db = await ref.read(databaseProvider.future);
    final raw = await Stores.meta.record('profile').get(db);
    return raw == null ? null : Me.fromJson(raw as JsonMap);
  }

  Future<void> _saveLocalProfile(Me me) async {
    final db = await ref.read(databaseProvider.future);
    await Stores.meta.record('profile').put(db, profileRecord(me));
  }
}

/// API client bound to the current server and token. Rebuilds only when the
/// server or token changes, not when the profile changes.
final apiClientProvider = Provider<ApiClient>((ref) {
  final key = ref.watch(
    sessionProvider.select((s) => (s.value?.serverUrl, s.value?.token)),
  );
  return ApiClient(
    serverUrl: key.$1 ?? defaultServerUrl(),
    token: key.$2,
    httpClient: ref.read(httpClientProvider),
    cache: key.$2 == null ? null : ref.read(responseCacheProvider),
    onReachability: (ok) => ref.read(reachabilityProvider.notifier).report(ok),
    onUnauthorized: () {
      final token = key.$2;
      if (token != null) ref.read(sessionProvider.notifier).expire(token);
    },
  );
});

/// Offline copies of server responses (connected mode).
final responseCacheProvider = Provider<ResponseCache>(
  (ref) => SembastResponseCache(() => ref.read(databaseProvider.future)),
);

/// The current mode.
final appModeProvider = Provider<AppMode>(
  (ref) =>
      ref.watch(sessionProvider.select((s) => s.value?.appMode)) ??
      AppMode.unset,
);

/// The signed-in (or on-device) user, null while unknown.
final meProvider = Provider<Me?>((ref) => ref.watch(sessionProvider).value?.me);
