import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:fairshare/core/theme/theme.dart';
import 'package:fairshare/core/auth/session.dart';

/// Light, dark or following the system, remembered on this device.
final themeModeProvider = NotifierProvider<ThemeModeController, ThemeMode>(
  ThemeModeController.new,
);

class ThemeModeController extends Notifier<ThemeMode> {
  @override
  ThemeMode build() {
    _load();
    return ThemeMode.system;
  }

  Future<void> _load() async {
    final saved = await ref.read(localStoreProvider).readThemeMode();
    final mode = ThemeMode.values.where((m) => m.name == saved).firstOrNull;
    if (mode != null && ref.mounted) state = mode;
  }

  Future<void> set(ThemeMode mode) async {
    state = mode;
    await ref.read(localStoreProvider).writeThemeMode(mode.name);
  }
}

/// The accent colour, remembered on this device.
final themeColorProvider = NotifierProvider<ThemeColorController, ThemeColor>(
  ThemeColorController.new,
);

class ThemeColorController extends Notifier<ThemeColor> {
  @override
  ThemeColor build() {
    _load();
    return ThemeColor.teal;
  }

  Future<void> _load() async {
    final saved = await ref.read(localStoreProvider).readThemeColor();
    if (saved != null && ref.mounted) state = ThemeColor.named(saved);
  }

  Future<void> set(ThemeColor color) async {
    state = color;
    await ref.read(localStoreProvider).writeThemeColor(color.name);
  }
}
