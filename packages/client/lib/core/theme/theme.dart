import 'package:cupertino_ui/cupertino_ui.dart'
    show CupertinoPageTransitionsBuilder;
import 'package:material_ui/material_ui.dart';

/// Accent colours people can pick in Account. Teal is the brand default.
/// Balance colours (green for owed, orange for owing) never change, so
/// money always reads the same whatever the accent.
enum ThemeColor {
  teal('Teal', Color(0xFF0E7C66)),
  blue('Blue', Color(0xFF1565C0)),
  indigo('Indigo', Color(0xFF3F51B5)),
  purple('Purple', Color(0xFF7B1FA2)),
  pink('Pink', Color(0xFFC2185B)),
  red('Red', Color(0xFFC62828)),
  orange('Orange', Color(0xFFE65100)),
  amber('Amber', Color(0xFFFFA000)),
  green('Green', Color(0xFF2E7D32)),
  brown('Brown', Color(0xFF6D4C41)),
  slate('Slate', Color(0xFF455A64));

  const ThemeColor(this.label, this.seed);

  final String label;
  final Color seed;

  static ThemeColor named(String? name) =>
      values.where((c) => c.name == name).firstOrNull ?? teal;
}

/// Semantic colors for balances.
@immutable
class BalanceColors extends ThemeExtension<BalanceColors> {
  const BalanceColors({
    required this.owed,
    required this.owe,
    required this.settled,
    required this.owedContainer,
    required this.oweContainer,
  });

  final Color owed;
  final Color owe;
  final Color settled;
  final Color owedContainer;
  final Color oweContainer;

  static BalanceColors of(BuildContext context) =>
      Theme.of(context).extension<BalanceColors>()!;

  Color forAmount(int amount) => amount > 0
      ? owed
      : amount < 0
      ? owe
      : settled;

  @override
  BalanceColors copyWith({
    Color? owed,
    Color? owe,
    Color? settled,
    Color? owedContainer,
    Color? oweContainer,
  }) => BalanceColors(
    owed: owed ?? this.owed,
    owe: owe ?? this.owe,
    settled: settled ?? this.settled,
    owedContainer: owedContainer ?? this.owedContainer,
    oweContainer: oweContainer ?? this.oweContainer,
  );

  @override
  BalanceColors lerp(BalanceColors? other, double t) {
    if (other == null) return this;
    return BalanceColors(
      owed: Color.lerp(owed, other.owed, t)!,
      owe: Color.lerp(owe, other.owe, t)!,
      settled: Color.lerp(settled, other.settled, t)!,
      owedContainer: Color.lerp(owedContainer, other.owedContainer, t)!,
      oweContainer: Color.lerp(oweContainer, other.oweContainer, t)!,
    );
  }
}

abstract final class AppTheme {
  static const radius = 20.0;

  static ThemeData light([ThemeColor color = ThemeColor.teal]) => _build(
    _scheme(color, Brightness.light),
    const BalanceColors(
      owed: Color(0xFF0B8A5F),
      owe: Color(0xFFD9541E),
      settled: Color(0xFF7B8A85),
      owedContainer: Color(0xFFD7F5E7),
      oweContainer: Color(0xFFFFE3D6),
    ),
  );

  static ThemeData dark([ThemeColor color = ThemeColor.teal]) => _build(
    _scheme(color, Brightness.dark),
    const BalanceColors(
      owed: Color(0xFF5FD9A6),
      owe: Color(0xFFFF9466),
      settled: Color(0xFF8E9C97),
      owedContainer: Color(0xFF0F3A2B),
      oweContainer: Color(0xFF452414),
    ),
  );

  static ColorScheme _scheme(ThemeColor color, Brightness brightness) {
    final scheme = ColorScheme.fromSeed(
      seedColor: color.seed,
      brightness: brightness,
      dynamicSchemeVariant: DynamicSchemeVariant.tonalSpot,
    );
    // The brand teal keeps its hand-tuned backgrounds; other accents use the
    // surfaces Material derives from their seed.
    if (color != ThemeColor.teal) return scheme;
    return scheme.copyWith(
      surface: brightness == Brightness.light
          ? const Color(0xFFF5FAF7)
          : const Color(0xFF0F1513),
    );
  }

  static ThemeData _build(ColorScheme scheme, BalanceColors balances) {
    final base = ThemeData(
      colorScheme: scheme,
      useMaterial3: true,
      // Bundled in packages/client, so the family carries the package prefix.
      fontFamily: 'packages/fairshare/Inter',
      visualDensity: VisualDensity.standard,
    );
    final text = base.textTheme.copyWith(
      headlineMedium: base.textTheme.headlineMedium?.copyWith(
        fontWeight: FontWeight.w700,
        letterSpacing: -0.5,
      ),
      headlineSmall: base.textTheme.headlineSmall?.copyWith(
        fontWeight: FontWeight.w700,
        letterSpacing: -0.3,
      ),
      titleLarge: base.textTheme.titleLarge?.copyWith(
        fontWeight: FontWeight.w700,
      ),
      titleMedium: base.textTheme.titleMedium?.copyWith(
        fontWeight: FontWeight.w600,
      ),
    );
    final rounded = RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(radius),
    );
    return base.copyWith(
      textTheme: text,
      scaffoldBackgroundColor: scheme.surface,
      extensions: [balances],
      appBarTheme: AppBarTheme(
        backgroundColor: scheme.surface,
        surfaceTintColor: Colors.transparent,
        scrolledUnderElevation: 0,
        centerTitle: false,
        titleTextStyle: text.titleLarge?.copyWith(color: scheme.onSurface),
      ),
      cardTheme: CardThemeData(
        elevation: 0,
        margin: EdgeInsets.zero,
        color: scheme.surfaceContainerLow,
        shape: rounded,
        clipBehavior: Clip.antiAlias,
      ),
      listTileTheme: ListTileThemeData(
        contentPadding: const EdgeInsets.symmetric(horizontal: 16),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
      ),
      inputDecorationTheme: InputDecorationTheme(
        filled: true,
        fillColor: scheme.surfaceContainerHighest.withValues(alpha: 0.5),
        border: OutlineInputBorder(
          borderRadius: BorderRadius.circular(16),
          borderSide: BorderSide.none,
        ),
        enabledBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(16),
          borderSide: BorderSide.none,
        ),
        focusedBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(16),
          borderSide: BorderSide(color: scheme.primary, width: 2),
        ),
        contentPadding: const EdgeInsets.symmetric(
          horizontal: 16,
          vertical: 14,
        ),
      ),
      filledButtonTheme: FilledButtonThemeData(
        style: FilledButton.styleFrom(
          minimumSize: const Size(64, 52),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(16),
          ),
          textStyle: text.titleMedium,
        ),
      ),
      outlinedButtonTheme: OutlinedButtonThemeData(
        style: OutlinedButton.styleFrom(
          minimumSize: const Size(64, 48),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(16),
          ),
        ),
      ),
      floatingActionButtonTheme: FloatingActionButtonThemeData(
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(18)),
      ),
      chipTheme: base.chipTheme.copyWith(
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
      ),
      navigationBarTheme: NavigationBarThemeData(
        backgroundColor: scheme.surfaceContainer,
        indicatorColor: scheme.primaryContainer,
        height: 68,
        labelBehavior: NavigationDestinationLabelBehavior.alwaysShow,
      ),
      navigationRailTheme: NavigationRailThemeData(
        backgroundColor: scheme.surfaceContainerLow,
        indicatorColor: scheme.primaryContainer,
      ),
      bottomSheetTheme: const BottomSheetThemeData(
        showDragHandle: true,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.vertical(top: Radius.circular(28)),
        ),
      ),
      dialogTheme: DialogThemeData(
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(28)),
      ),
      snackBarTheme: SnackBarThemeData(
        behavior: SnackBarBehavior.floating,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(14)),
      ),
      dividerTheme: DividerThemeData(
        color: scheme.outlineVariant.withValues(alpha: 0.5),
        space: 1,
      ),
      pageTransitionsTheme: const PageTransitionsTheme(
        builders: {
          TargetPlatform.android: FadeForwardsPageTransitionsBuilder(),
          TargetPlatform.iOS: CupertinoPageTransitionsBuilder(),
          TargetPlatform.macOS: CupertinoPageTransitionsBuilder(),
          TargetPlatform.linux: FadeForwardsPageTransitionsBuilder(),
          TargetPlatform.windows: FadeForwardsPageTransitionsBuilder(),
        },
      ),
    );
  }
}

/// Parses `#RRGGBB` colors from the API.
Color? parseHexColor(String? hex) {
  if (hex == null) return null;
  var value = hex.replaceFirst('#', '');
  if (value.length == 6) value = 'FF$value';
  final parsed = int.tryParse(value, radix: 16);
  return parsed == null ? null : Color(parsed);
}

String toHexColor(Color color) {
  final argb = color.toARGB32();
  return '#${(argb & 0xFFFFFF).toRadixString(16).padLeft(6, '0').toUpperCase()}';
}

/// Palette offered for avatars and groups, with the names screen readers
/// announce for each colour.
const swatches = <({Color color, String name})>[
  (color: Color(0xFF0E7C66), name: 'Deep teal'),
  (color: Color(0xFF00897B), name: 'Teal'),
  (color: Color(0xFF1E88E5), name: 'Blue'),
  (color: Color(0xFF5E35B1), name: 'Deep purple'),
  (color: Color(0xFF8E24AA), name: 'Purple'),
  (color: Color(0xFFD81B60), name: 'Pink'),
  (color: Color(0xFFE53935), name: 'Red'),
  (color: Color(0xFFF4511E), name: 'Deep orange'),
  (color: Color(0xFFFB8C00), name: 'Orange'),
  (color: Color(0xFFC0A000), name: 'Mustard'),
  (color: Color(0xFF43A047), name: 'Green'),
  (color: Color(0xFF546E7A), name: 'Slate'),
];

final palette = [for (final s in swatches) s.color];
