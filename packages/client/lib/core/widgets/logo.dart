import 'package:material_ui/material_ui.dart';

/// The app mark, drawn like docs/brand/logo/svg/fairshare-icon.svg: a white
/// and a mint coin overlapping on a flat teal tile, which is lighter on dark
/// backgrounds (fairshare-icon-on-dark.svg).
class AppLogo extends StatelessWidget {
  const AppLogo({super.key, this.size = 48});

  final double size;

  @override
  Widget build(BuildContext context) => Semantics(
    label: 'Fairshare',
    image: true,
    child: CustomPaint(
      size: Size.square(size),
      painter: _LogoPainter(
        Theme.of(context).brightness == Brightness.dark
            ? const Color(0xFF12907A)
            : const Color(0xFF0E7C66),
      ),
    ),
  );
}

class _LogoPainter extends CustomPainter {
  const _LogoPainter(this.tile);

  final Color tile;

  // Geometry of the kit's 128-unit grid (docs/brand/scripts/build.py).
  static const _grid = 128.0;
  static const _left = Offset(48, 64);
  static const _right = Offset(80, 64);
  static const _radius = 30.0;
  static const _cut = 34.0;
  static const _corner = Radius.circular(28);

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / _grid);
    canvas.drawRRect(
      RRect.fromRectAndRadius(const Rect.fromLTWH(0, 0, _grid, _grid), _corner),
      Paint()..color = tile,
    );
    Path circle(Offset center, double radius) =>
        Path()..addOval(Rect.fromCircle(center: center, radius: radius));
    canvas.drawPath(
      Path.combine(
        PathOperation.difference,
        circle(_left, _radius),
        circle(_right, _cut),
      ),
      Paint()..color = const Color(0xFFFFFFFF),
    );
    canvas.drawCircle(
      _right,
      _radius,
      Paint()..color = const Color(0xFF9DEBCF),
    );
  }

  @override
  bool shouldRepaint(_LogoPainter oldDelegate) => tile != oldDelegate.tile;
}
