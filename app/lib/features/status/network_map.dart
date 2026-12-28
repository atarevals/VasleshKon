part of 'view.dart';

class _NetworkMap extends StatelessWidget {
  const _NetworkMap({
    required this.model,
    required this.onToggle,
    required this.onPower,
    required this.busy,
  });
  final VoidCallback? onPower;
  final bool busy;
  final StatusViewModel model;
  final void Function(StatusService service, bool on) onToggle;

  @override
  Widget build(BuildContext context) => SizedBox(
    height: 242,
    width: 420,
    child: LayoutBuilder(
      builder: (context, bounds) {
        final spread = (bounds.maxWidth - 80) / 2;
        final active = model.phase == StatusPhase.running && !model.stale;
        return Stack(
          alignment: Alignment.topCenter,
          children: [
            Positioned.fill(
              child: IgnorePointer(
                child: CustomPaint(painter: _Mesh(context.dark)),
              ),
            ),
            for (final (i, service) in StatusService.values.indexed)
              Positioned.fill(
                child: IgnorePointer(
                  child: _Branch(
                    dx: (i - 1) * spread,
                    selected: model.selected.contains(service),
                    live: active && model.applied.contains(service),
                    pending:
                        model.applied.contains(service) !=
                        model.selected.contains(service),
                  ),
                ),
              ),
            Positioned(
              top: 0,
              child: _Beacon(
                power: true,
                connected: active,
                busy: busy,
                stop: model.canStop || active,
                onPressed: onPower,
              ),
            ),
            for (final (i, service) in StatusService.values.indexed)
              Positioned(
                top: 160,
                left: bounds.maxWidth / 2 - 40 + (i - 1) * spread,
                child: _AppTile(
                  key: ValueKey(service),
                  service: service,
                  selected: model.selected.contains(service),
                  onChanged: model.canSelect && !busy
                      ? () =>
                            onToggle(service, !model.selected.contains(service))
                      : null,
                ),
              ),
          ],
        );
      },
    ),
  );
}

class _AppTile extends StatefulWidget {
  const _AppTile({
    required this.service,
    required this.selected,
    required this.onChanged,
    super.key,
  });
  final StatusService service;
  final bool selected;
  final VoidCallback? onChanged;
  @override
  State<_AppTile> createState() => _AppTileState();
}

class _AppTileState extends State<_AppTile> {
  bool hover = false, down = false, focused = false;
  @override
  Widget build(BuildContext context) {
    final active = widget.selected;
    final canTap = widget.onChanged != null;
    final hot = canTap && (hover || focused);
    final duration = context.motion(210);
    return Semantics(
      label: widget.service.title,
      toggled: active,
      enabled: canTap,
      button: true,
      onTap: widget.onChanged,
      excludeSemantics: true,
      child: Tooltip(
        message: widget.service.title,
        waitDuration: const Duration(milliseconds: 350),
        child: InkWell(
          onTap: widget.onChanged,
          mouseCursor: canTap
              ? SystemMouseCursors.click
              : SystemMouseCursors.basic,
          splashFactory: NoSplash.splashFactory,
          hoverColor: Colors.transparent,
          focusColor: Colors.transparent,
          highlightColor: Colors.transparent,
          onHover: (v) => setState(() => hover = v),
          onHighlightChanged: (v) {
            if (mounted) setState(() => down = v);
          },
          onFocusChange: (v) {
            if (mounted) setState(() => focused = v);
          },
          // Moving the hit target too can repeatedly enter and exit at its edge.
          child: IgnorePointer(
            child: SizedBox.square(
              dimension: 80,
              child: Center(
                child: AnimatedSlide(
                  offset: Offset(0, hot && !down ? -.045 : 0),
                  curve: Curves.easeOutCubic,
                  duration: duration,
                  child: AnimatedScale(
                    scale: down
                        ? 0.96
                        : hot
                        ? 1.04
                        : 1,
                    curve: Curves.easeOutCubic,
                    duration: duration,
                    child: AnimatedContainer(
                      curve: Curves.easeOutCubic,
                      width: 66,
                      height: 66,
                      duration: duration,
                      decoration: BoxDecoration(
                        color: active
                            ? Color.alphaBlend(
                                accentColor.withValues(alpha: .075),
                                context.panel,
                              )
                            : context.panel,
                        borderRadius: BorderRadius.circular(20),
                        border: Border.all(
                          width: focused
                              ? 2.5
                              : active
                              ? 1.6
                              : 1,
                          color: focused
                              ? context.orangeInk
                              : active
                              ? accentColor
                              : hot
                              ? context.muted
                              : context.line,
                        ),
                        boxShadow: [
                          BoxShadow(
                            color: active
                                ? accentColor.withValues(
                                    alpha: hot ? 0.26 : .10,
                                  )
                                : Colors.black.withValues(alpha: .08),
                            blurRadius: hot ? 24 : 12,
                            offset: const Offset(0, 5),
                          ),
                        ],
                      ),
                      child: Stack(
                        clipBehavior: Clip.none,
                        alignment: Alignment.center,
                        children: [
                          AnimatedScale(
                            scale: active ? 1.15 : 1,
                            duration: duration,
                            curve: Curves.easeOutBack,
                            child: AnimatedOpacity(
                              opacity: active || hot ? 1 : .49,
                              duration: duration,
                              child: _ServiceIcon(widget.service),
                            ),
                          ),
                          Positioned(
                            right: -5,
                            bottom: -5,
                            child: AnimatedScale(
                              scale: active ? 1 : 0,
                              duration: duration,
                              curve: Curves.easeOutBack,
                              child: Container(
                                width: 21,
                                height: 21,
                                decoration: BoxDecoration(
                                  color: accentColor,
                                  shape: BoxShape.circle,
                                  border: Border.all(
                                    width: 2,
                                    color: context.palette.surface,
                                  ),
                                ),
                                child: const Icon(
                                  Icons.check_rounded,
                                  size: 14,
                                  color: Colors.white,
                                ),
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _Beacon extends StatefulWidget {
  const _Beacon({
    this.power = false,
    this.connected = false,
    this.busy = false,
    this.stop = false,
    this.onPressed,
  });
  final bool power, connected, busy, stop;
  final VoidCallback? onPressed;

  @override
  State<_Beacon> createState() => _BeaconState();
}

class _BeaconState extends State<_Beacon> with SingleTickerProviderStateMixin {
  bool hover = false, down = false, focused = false;
  late final _cycle = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 2400),
  );
  void _sync() {
    if (!MediaQuery.disableAnimationsOf(context) &&
        TickerMode.valuesOf(context).enabled &&
        (widget.connected || widget.busy)) {
      if (!_cycle.isAnimating) _cycle.repeat();
    } else {
      _cycle.stop();
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(_Beacon oldWidget) {
    super.didUpdateWidget(oldWidget);
    _sync();
  }

  @override
  void dispose() {
    _cycle.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final enabled = widget.onPressed != null;
    final label = widget.stop ? 'Disconnect' : 'Connect';
    final hot = enabled && (hover || focused);
    final target = widget.connected ? 1.0 : 0.0;
    return SizedBox.square(
      dimension: 148,
      child: Stack(
        alignment: Alignment.center,
        children: [
          IgnorePointer(
            child: AnimatedScale(
              duration: context.motion(165),
              curve: Curves.easeOutCubic,
              scale: enabled && down
                  ? .94
                  : hot
                  ? 1.045
                  : 1,
              child: TweenAnimationBuilder<double>(
                duration: context.motion(490),
                curve: Curves.easeInOutCubic,
                tween: Tween(begin: target, end: target),
                builder: (context, t, _) {
                  final size = widget.power ? 94 - 26 * t : 88.0;
                  final color = Color.lerp(
                    accentColor,
                    const Color(0xFF10B979),
                    t,
                  )!;
                  return CustomPaint(
                    painter: _Halo(
                      _cycle,
                      color: color,
                      diameter: size,
                      focused: enabled && focused,
                    ),
                    child: Center(
                      child: Container(
                        width: size,
                        height: size,
                        decoration: BoxDecoration(
                          shape: BoxShape.circle,
                          gradient: LinearGradient(
                            begin: Alignment.topLeft,
                            end: Alignment.bottomRight,
                            colors: [
                              Color.lerp(color, Colors.white, .24)!,
                              color,
                              Color.lerp(color, Colors.black, .11)!,
                            ],
                          ),
                          border: Border.all(
                            color: Colors.white.withValues(alpha: .28),
                            width: 1.2,
                          ),
                          boxShadow: [
                            BoxShadow(
                              color: color.withValues(alpha: .32),
                              blurRadius: 28,
                              offset: const Offset(0, 6),
                            ),
                          ],
                        ),
                        alignment: Alignment.center,
                        child: widget.power
                            ? _PowerGlyph(t)
                            : const LogoMark(size: 57, color: Colors.white),
                      ),
                    ),
                  );
                },
              ),
            ),
          ),
          if (widget.power)
            Semantics(
              key: const ValueKey('power'),
              button: true,
              enabled: enabled,
              toggled: widget.connected,
              label: label,
              onTap: widget.onPressed,
              excludeSemantics: true,
              child: Tooltip(
                message: widget.busy
                    ? 'Working…'
                    : enabled
                    ? label
                    : '',
                waitDuration: const Duration(milliseconds: 450),
                child: ClipOval(
                  child: InkWell(
                    mouseCursor: enabled
                        ? SystemMouseCursors.click
                        : widget.busy
                        ? SystemMouseCursors.progress
                        : SystemMouseCursors.basic,
                    onTap: widget.onPressed,
                    onHover: (v) => setState(() => hover = v),
                    onFocusChange: (v) {
                      if (mounted) setState(() => focused = v);
                    },
                    onHighlightChanged: (v) {
                      if (mounted) setState(() => down = v);
                    },
                    splashFactory: NoSplash.splashFactory,
                    overlayColor: const WidgetStatePropertyAll(
                      Colors.transparent,
                    ),
                    child: const SizedBox.square(dimension: 100),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

// Both glyphs share the same timeline so a reversal picks up mid-transition.
class _PowerGlyph extends StatelessWidget {
  const _PowerGlyph(this.t);
  final double t;

  @override
  Widget build(BuildContext context) {
    final reveal = Curves.easeOutBack.transform(t);
    return Stack(
      alignment: Alignment.center,
      children: [
        if (t < 1)
          Opacity(
            opacity: 1 - t,
            child: Transform.rotate(
              angle: t * 1.15,
              child: Transform.scale(
                scale: 1 - .63 * t,
                child: const Icon(
                  Icons.power_settings_new_rounded,
                  size: 49,
                  color: Colors.white,
                ),
              ),
            ),
          ),
        Opacity(
          opacity: t,
          child: Transform.rotate(
            angle: (reveal - 1) * .85,
            child: Transform.scale(
              scale: .35 + .65 * reveal,
              child: const LogoMark(size: 44, color: Colors.white),
            ),
          ),
        ),
      ],
    );
  }
}

class _Halo extends CustomPainter {
  _Halo(
    this.pulse, {
    required this.color,
    required this.diameter,
    required this.focused,
  }) : pulsing = pulse.isAnimating,
       super(repaint: pulse);
  final bool pulsing;
  final Color color;
  final double diameter;
  final bool focused;
  final AnimationController pulse;
  @override
  void paint(Canvas canvas, Size size) {
    final c = size.center(Offset.zero);
    final p = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1;
    final radius = diameter / 2;
    canvas.drawCircle(c, radius + 9, p..color = color.withValues(alpha: .29));
    canvas.drawCircle(c, radius + 22, p..color = color.withValues(alpha: .13));
    if (focused) {
      canvas.drawCircle(
        c,
        radius + 5,
        p
          ..strokeWidth = 2.0
          ..color = color,
      );
      p.strokeWidth = 1;
    }
    if (!pulse.isAnimating) return;
    for (final phase in [0.0, .5]) {
      final t = (pulse.value + phase) % 1;
      canvas.drawCircle(
        c,
        radius + 26 * t,
        p..color = color.withValues(alpha: .45 * (1 - t)),
      );
    }
  }

  @override
  bool shouldRepaint(_Halo old) =>
      old.pulsing != pulsing ||
      old.color != color ||
      old.diameter != diameter ||
      old.focused != focused ||
      old.pulse != pulse;
}

class _Mesh extends CustomPainter {
  _Mesh(this.dark);
  final bool dark;
  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(size.width / 2, 104);
    final pen = Paint();
    for (var dx = -12; dx <= 12; dx++) {
      for (var dy = -4; dy <= 6; dy++) {
        final pos = center + Offset(dx * 17.0, dy * 17.0);
        final amount = math.max(
          0.0,
          1.0 - math.pow(dx / 12, 2) - math.pow(dy / 6, 2),
        );
        if (amount > 0) {
          canvas.drawCircle(
            pos,
            1,
            pen
              ..color = (dark ? Colors.white : Colors.black).withValues(
                alpha: .13 * amount,
              ),
          );
        }
      }
    }
  }

  @override
  bool shouldRepaint(_Mesh old) => dark != old.dark;
}

class _Branch extends StatefulWidget {
  const _Branch({
    required this.dx,
    required this.live,
    required this.selected,
    required this.pending,
  });
  final double dx;
  final bool live, selected, pending;
  @override
  State<_Branch> createState() => _BranchState();
}

class _BranchState extends State<_Branch> with SingleTickerProviderStateMixin {
  late final _flow = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1850),
  );
  void _sync() {
    if (widget.live &&
        !widget.pending &&
        !MediaQuery.disableAnimationsOf(context) &&
        TickerMode.valuesOf(context).enabled) {
      if (!_flow.isAnimating) _flow.repeat();
    } else {
      _flow.stop();
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(_Branch old) {
    super.didUpdateWidget(old);
    _sync();
  }

  @override
  void dispose() {
    _flow.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => RepaintBoundary(
    child: TweenAnimationBuilder<double>(
      duration: context.motion(320),
      curve: Curves.easeInOutCubic,
      tween: Tween(begin: 0, end: widget.selected ? 1 : 0),
      builder: (_, strength, _) => TweenAnimationBuilder<Color?>(
        duration: context.motion(430),
        curve: Curves.easeInOutCubic,
        tween: ColorTween(
          end: widget.live && !widget.pending
              ? (context.dark
                    ? const Color(0xFF24CF91)
                    : const Color(0xFF079B66))
              : accentColor.withValues(alpha: .74),
        ),
        builder: (_, color, _) => CustomPaint(
          painter: _RoutePainter(
            widget.dx,
            strength,
            context.dark ? const Color(0xFF33353D) : const Color(0xFFDBDEE5),
            color!,
            widget.pending,
            _flow,
          ),
        ),
      ),
    ),
  );
}

class _RoutePainter extends CustomPainter {
  _RoutePainter(
    this.dx,
    this.strength,
    this.off,
    this.route,
    this.pending,
    this.flow,
  ) : super(repaint: flow);
  final double dx, strength;
  final bool pending;
  final Color off, route;
  final AnimationController flow;
  @override
  void paint(Canvas canvas, Size size) {
    final x = size.width / 2;
    final path = Path()..moveTo(x, 74);
    if (dx != 0) {
      path.lineTo(x + dx - dx.sign * 24, 74);
      path.quadraticBezierTo(x + dx, 74, x + dx, 98);
    }
    path.lineTo(x + dx, 200);
    final metric = path.computeMetrics().first;
    final pen = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2.6
      ..strokeCap = StrokeCap.round
      ..color = off;
    canvas.drawPath(path, pen);
    if (strength == 0) return;
    pen.color = route;
    final length = metric.length * strength;
    if (pending) {
      for (double d = 0; d < length; d += 10) {
        canvas.drawPath(metric.extractPath(d, math.min(length, d + 4)), pen);
      }
    } else {
      canvas.drawPath(metric.extractPath(0, length), pen);
    }
    if (flow.isAnimating) {
      final phase = (flow.value + dx.sign * .22 + 1) % 1;
      final head = length * phase;
      final pos = metric.getTangentForOffset(head)!.position;
      for (var i = 1; i <= 6; i++) {
        final tail = head - 5 * i;
        if (tail < 0) break;
        pen.color = Colors.white.withValues(alpha: (7 - i) * .10);
        canvas.drawPath(metric.extractPath(tail, tail + 5), pen);
      }
      canvas.drawCircle(pos, 7, Paint()..color = route.withValues(alpha: .32));
      canvas.drawCircle(pos, 3, Paint()..color = Colors.white);
    }
  }

  @override
  bool shouldRepaint(_RoutePainter old) => true;
}

class _ServiceIcon extends StatelessWidget {
  const _ServiceIcon(this.service);
  final StatusService service;
  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: Container(
      width: 36,
      height: 36,
      decoration: BoxDecoration(
        color: switch (service) {
          StatusService.discord => const Color(0xFF5865F2),
          StatusService.roblox => const Color(0xFF292C33),
          StatusService.wattpad => const Color(0xFFFF642B),
        },
        borderRadius: BorderRadius.circular(11),
      ),
      child: CustomPaint(painter: _ServiceGlyph(service)),
    ),
  );
}

class _ServiceGlyph extends CustomPainter {
  const _ServiceGlyph(this.service);
  final StatusService service;
  @override
  void paint(Canvas canvas, Size size) {
    final fill = Paint()..color = Colors.white;
    final path = Path()..fillType = PathFillType.evenOdd;
    switch (service) {
      case StatusService.discord:
        path.moveTo(6, 23);
        path.quadraticBezierTo(6, 16, 10.5, 10.8);
        path.lineTo(15, 9.5);
        path.lineTo(16, 11.3);
        path.lineTo(20, 11.3);
        path.lineTo(21, 9.5);
        path.lineTo(25.5, 10.8);
        path.quadraticBezierTo(30, 16, 30, 23);
        path.quadraticBezierTo(28, 25, 24, 26.4);
        path.lineTo(22.5, 24);
        path.lineTo(25, 22.4);
        path.quadraticBezierTo(18, 25.6, 11, 22.4);
        path.lineTo(13.5, 24);
        path.lineTo(12, 26.4);
        path.close();
        for (final x in [14.0, 22.0]) {
          path.addOval(
            Rect.fromCenter(center: Offset(x, 18.5), width: 4.1, height: 4.8),
          );
        }
      case StatusService.roblox:
        canvas.translate(18, 18);
        canvas.rotate(.235);
        path.addRect(const Rect.fromLTWH(-9.6, -9.6, 19.2, 19.2));
        path.addRect(const Rect.fromLTWH(-3, -3, 6, 6));
      case StatusService.wattpad:
        fill
          ..style = PaintingStyle.stroke
          ..strokeWidth = 3.6
          ..strokeCap = StrokeCap.round
          ..strokeJoin = StrokeJoin.round;
        path.moveTo(7, 20);
        path.lineTo(14, 14);
        path.lineTo(12.5, 22);
        path.lineTo(21.3, 13.4);
        path.lineTo(19.2, 22);
        path.lineTo(29, 13.8);
    }
    canvas.drawPath(path, fill);
  }

  @override
  bool shouldRepaint(_ServiceGlyph old) => old.service != service;
}
