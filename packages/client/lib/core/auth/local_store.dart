import 'dart:convert';

import 'package:flutter_secure_storage/flutter_secure_storage.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'package:splitspends/core/log.dart';
import 'package:splitspends/core/models/json.dart';

/// Device persistence for the session (server URL, token) and preferences.
abstract class LocalStore {
  Future<String?> readServerUrl();
  Future<void> writeServerUrl(String url);
  Future<String?> readToken();
  Future<void> writeToken(String? token);
  Future<String?> readThemeMode();
  Future<void> writeThemeMode(String mode);
  Future<String?> readThemeColor();
  Future<void> writeThemeColor(String color);

  /// `local` or `connected`; null until the user picks on the welcome screen.
  Future<String?> readAppMode();
  Future<void> writeAppMode(String? mode);

  /// What this device keeps about an encrypted account, its key included on
  /// phones (see KeyRing).
  Future<String?> readVault(String account);
  Future<void> writeVault(String account, String? value);

  /// The accounts known as encrypted (see SealedAccounts). Not with their
  /// keys, because a phone can lose what is in its keystore.
  Future<List<JsonMap>> readSealed();
  Future<void> writeSealed(List<JsonMap> accounts);
}

/// Token in the platform keychain/keystore, the rest in shared preferences.
class DeviceLocalStore implements LocalStore {
  DeviceLocalStore({FlutterSecureStorage? secure})
    : _secure = secure ?? const FlutterSecureStorage();

  static const _serverKey = 'server_url';
  static const _tokenKey = 'session_token';
  static const _themeKey = 'theme_mode';
  static const _colorKey = 'theme_color';
  static const _modeKey = 'app_mode';
  static const _sealedKey = 'encrypted_accounts';

  final FlutterSecureStorage _secure;

  @override
  Future<String?> readServerUrl() async =>
      (await SharedPreferences.getInstance()).getString(_serverKey);

  @override
  Future<void> writeServerUrl(String url) async =>
      (await SharedPreferences.getInstance()).setString(_serverKey, url);

  @override
  Future<String?> readToken() async {
    try {
      return await _secure.read(key: _tokenKey);
    } catch (error, stack) {
      // An unreadable keystore means signing in again; the log keeps why.
      log('auth.token.unreadable', error: error, stack: stack);
      return null;
    }
  }

  @override
  Future<void> writeToken(String? token) async {
    if (token == null) {
      await _secure.delete(key: _tokenKey);
    } else {
      await _secure.write(key: _tokenKey, value: token);
    }
  }

  @override
  Future<String?> readThemeMode() async =>
      (await SharedPreferences.getInstance()).getString(_themeKey);

  @override
  Future<void> writeThemeMode(String mode) async =>
      (await SharedPreferences.getInstance()).setString(_themeKey, mode);

  @override
  Future<String?> readThemeColor() async =>
      (await SharedPreferences.getInstance()).getString(_colorKey);

  @override
  Future<void> writeThemeColor(String color) async =>
      (await SharedPreferences.getInstance()).setString(_colorKey, color);

  @override
  Future<String?> readAppMode() async =>
      (await SharedPreferences.getInstance()).getString(_modeKey);

  @override
  Future<void> writeAppMode(String? mode) async {
    final prefs = await SharedPreferences.getInstance();
    if (mode == null) {
      await prefs.remove(_modeKey);
    } else {
      await prefs.setString(_modeKey, mode);
    }
  }

  @override
  Future<String?> readVault(String account) async {
    try {
      return await _secure.read(key: 'vault_$account');
    } catch (error, stack) {
      // Such as on a phone restored from a backup, which starts as a new one.
      log('auth.vault.unreadable', error: error, stack: stack);
      return null;
    }
  }

  @override
  Future<void> writeVault(String account, String? value) => value == null
      ? _secure.delete(key: 'vault_$account')
      : _secure.write(key: 'vault_$account', value: value);

  // Not caught when unreadable: taking an encrypted account for a readable
  // one would send its expenses in the clear.
  @override
  Future<List<JsonMap>> readSealed() async {
    final raw = (await SharedPreferences.getInstance()).getString(_sealedKey);
    return raw == null ? const [] : (jsonDecode(raw) as List).cast<JsonMap>();
  }

  @override
  Future<void> writeSealed(List<JsonMap> accounts) async =>
      (await SharedPreferences.getInstance()).setString(
        _sealedKey,
        jsonEncode(accounts),
      );
}

/// In-memory store for tests.
class MemoryLocalStore implements LocalStore {
  MemoryLocalStore({
    this.serverUrl,
    this.token,
    this.themeMode,
    this.themeColor,
    this.appMode,
  });

  String? serverUrl;
  String? token;
  String? themeMode;
  String? themeColor;
  String? appMode;
  final vaults = <String, String>{};
  List<JsonMap> sealed = const [];

  @override
  Future<List<JsonMap>> readSealed() async => sealed;

  @override
  Future<void> writeSealed(List<JsonMap> accounts) async => sealed = accounts;

  @override
  Future<String?> readVault(String account) async => vaults[account];

  @override
  Future<void> writeVault(String account, String? value) async =>
      value == null ? vaults.remove(account) : vaults[account] = value;

  @override
  Future<String?> readServerUrl() async => serverUrl;

  @override
  Future<void> writeServerUrl(String url) async => serverUrl = url;

  @override
  Future<String?> readToken() async => token;

  @override
  Future<void> writeToken(String? token) async => this.token = token;

  @override
  Future<String?> readThemeMode() async => themeMode;

  @override
  Future<void> writeThemeMode(String mode) async => themeMode = mode;

  @override
  Future<String?> readThemeColor() async => themeColor;

  @override
  Future<void> writeThemeColor(String color) async => themeColor = color;

  @override
  Future<String?> readAppMode() async => appMode;

  @override
  Future<void> writeAppMode(String? mode) async => appMode = mode;
}
