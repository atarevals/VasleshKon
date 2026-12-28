import 'package:material_ui/material_ui.dart';

const bgColor = Color(0xFF0D0E11);
const sideColor = Color(0xFF131418);
const cardColor = Color(0xFF1B1D22);
const accentColor = Color(0xFFFF5300);
const focusColor = Color(0xFFFF935E);
const headingFont = 'Segoe UI';

extension Palette on BuildContext {
  ColorScheme get palette => Theme.of(this).colorScheme;
  bool get dark => palette.brightness == Brightness.dark;
  Color get panel => palette.surfaceContainer;
  Color get line => palette.outlineVariant;
  Color get muted => palette.onSurfaceVariant;
  Color get ink => palette.onSurface;
  Color get orangeInk => palette.secondary;
  Color get active => dark ? const Color(0xFF5AD6A1) : const Color(0xFF007650);
  Duration motion(int ms) => MediaQuery.disableAnimationsOf(this)
      ? Duration.zero
      : Duration(milliseconds: ms);
}

ButtonStyle secondaryButton(BuildContext context) => FilledButton.styleFrom(
  backgroundColor: context.palette.surfaceContainerHighest,
  foregroundColor: context.ink,
);
ButtonStyle dangerButton(BuildContext context) => FilledButton.styleFrom(
  backgroundColor: context.palette.errorContainer,
  foregroundColor: context.palette.error,
);

ThemeData appTheme({bool light = false}) {
  final surface = light ? const Color(0xFFF6F7F9) : bgColor;
  final panel = light ? Colors.white : cardColor;
  final ink = light ? bgColor : Colors.white;
  final muted = light ? const Color(0xFF5C626E) : const Color(0xFFA4A8B3);
  final border = light ? const Color(0xFFE0E2E7) : const Color(0xFF303238);
  final faint = light ? const Color(0xFFFFE7DA) : const Color(0xFF372017);
  final accentInk = light ? const Color(0xFFB63B00) : const Color(0xFFFF793D);
  final neutral = light ? const Color(0xFFE9EBF0) : const Color(0xFF292C33);
  final scheme =
      ColorScheme.fromSeed(
        seedColor: accentColor,
        brightness: light ? Brightness.light : Brightness.dark,
      ).copyWith(
        primary: accentColor,
        onPrimary: Colors.white,
        primaryContainer: faint,
        onPrimaryContainer: accentInk,
        secondary: accentInk,
        secondaryContainer: faint,
        onSecondaryContainer: accentInk,
        surface: surface,
        onSurface: ink,
        onSurfaceVariant: muted,
        surfaceContainerLowest: surface,
        surfaceContainerLow: light ? Colors.white : sideColor,
        surfaceContainer: panel,
        surfaceContainerHigh: panel,
        surfaceContainerHighest: neutral,
        surfaceTint: Colors.transparent,
        outline: muted,
        outlineVariant: border,
        error: light ? const Color(0xFFAB2036) : const Color(0xFFFF9198),
        errorContainer: light
            ? const Color(0xFFFFE5E8)
            : const Color(0xFF3B2026),
      );
  const weight = TextStyle(
    fontFamily: headingFont,
    fontWeight: FontWeight.w600,
    fontSize: 14,
  );
  final rounded = RoundedRectangleBorder(
    borderRadius: BorderRadius.circular(12),
  );
  return ThemeData(
    colorScheme: scheme,
    fontFamily: headingFont,
    scaffoldBackgroundColor: surface,
    dividerColor: border,
    focusColor: accentInk.withValues(alpha: .18),
    splashFactory: InkSparkle.splashFactory,
    navigationRailTheme: NavigationRailThemeData(
      backgroundColor: scheme.surfaceContainerLow,
      selectedLabelTextStyle: weight.copyWith(color: accentInk),
      unselectedLabelTextStyle: weight.copyWith(
        color: muted,
        fontWeight: FontWeight.w500,
      ),
      selectedIconTheme: IconThemeData(color: accentInk, size: 22),
      unselectedIconTheme: IconThemeData(color: muted, size: 22),
      indicatorColor: faint,
      indicatorShape: rounded,
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: scheme.surfaceContainerLow,
      indicatorColor: faint,
      height: 68,
    ),
    chipTheme: ChipThemeData(
      backgroundColor: panel,
      selectedColor: faint,
      shape: rounded,
      side: BorderSide(color: border),
      labelStyle: weight.copyWith(color: ink),
    ),
    switchTheme: SwitchThemeData(
      materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
      trackOutlineColor: const WidgetStatePropertyAll(Colors.transparent),
      thumbColor: const WidgetStatePropertyAll(Colors.white),
      trackColor: WidgetStateProperty.resolveWith((states) {
        final selected = states.contains(WidgetState.selected);
        final color = selected
            ? accentColor
            : light
            ? const Color(0xFFB4B9C2)
            : const Color(0xFF464952);
        return states.contains(WidgetState.disabled)
            ? color.withValues(alpha: .48)
            : color;
      }),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style:
          FilledButton.styleFrom(
            minimumSize: const Size(104, 44),
            padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 12),
            textStyle: weight,
            shape: rounded,
            disabledBackgroundColor: neutral.withValues(alpha: .62),
            disabledForegroundColor: muted.withValues(alpha: .78),
          ).copyWith(
            side: WidgetStateProperty.resolveWith(
              (states) => states.contains(WidgetState.focused)
                  ? BorderSide(color: light ? bgColor : focusColor, width: 2)
                  : null,
            ),
          ),
    ),
  );
}

class LogoMark extends StatelessWidget {
  const LogoMark({super.key, required this.size, this.color = accentColor});
  final double size;
  final Color color;
  @override
  Widget build(BuildContext context) => Image.asset(
    'assets/mark.png',
    width: size,
    height: size,
    color: color,
    filterQuality: FilterQuality.high,
    excludeFromSemantics: true,
  );
}

class Appearance extends InheritedWidget {
  const Appearance({super.key, required this.toggle, required super.child});
  final VoidCallback toggle;
  static Appearance? of(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<Appearance>();
  @override
  bool updateShouldNotify(Appearance oldWidget) => toggle != oldWidget.toggle;
}
