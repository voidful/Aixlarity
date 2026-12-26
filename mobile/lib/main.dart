import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'access.dart';
import 'account.dart';
import 'common.dart';
import 'dashboard.dart';
import 'demo.dart';
import 'relay.dart';
import 'session.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(Aixlarity(Session(Relay(), SecureVault())));
}

ThemeData _theme(Brightness brightness) {
  final dark = brightness == Brightness.dark;
  final colors = ColorScheme.fromSeed(seedColor: teal, brightness: brightness).copyWith(
    primary: dark ? mint : teal,
    onPrimary: dark ? ink : Colors.white,
    surface: dark ? const Color(0xff142532) : Colors.white,
    outlineVariant: dark ? const Color(0xff2d424e) : const Color(0xffdce6e9),
  );
  final backdrop = dark ? ink : const Color(0xfff3f7f8);
  final theme = ThemeData(useMaterial3: true, colorScheme: colors, scaffoldBackgroundColor: backdrop);
  const button = ButtonStyle(
    minimumSize: WidgetStatePropertyAll(Size(44, 52)),
    padding: WidgetStatePropertyAll(EdgeInsets.symmetric(vertical: 13, horizontal: 18)),
    shape: WidgetStatePropertyAll(
      RoundedRectangleBorder(borderRadius: BorderRadius.all(Radius.circular(16))),
    ),
  );
  return theme.copyWith(
    appBarTheme: AppBarTheme(
      centerTitle: false,
      backgroundColor: backdrop,
      surfaceTintColor: Colors.transparent,
    ),
    textTheme: theme.textTheme.copyWith(
      headlineMedium: theme.textTheme.headlineMedium?.copyWith(
        fontWeight: FontWeight.bold,
        letterSpacing: -.7,
      ),
      headlineSmall: theme.textTheme.headlineSmall?.copyWith(fontWeight: FontWeight.bold),
      titleLarge: theme.textTheme.titleLarge?.copyWith(fontWeight: FontWeight.w600),
      bodyLarge: theme.textTheme.bodyLarge?.copyWith(height: 1.5),
      bodyMedium: theme.textTheme.bodyMedium?.copyWith(height: 1.5, color: colors.onSurfaceVariant),
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: colors.surface,
      indicatorColor: colors.primaryContainer,
      elevation: 0,
      height: 74,
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: colors.surface,
      border: OutlineInputBorder(borderRadius: BorderRadius.circular(14)),
    ),
    filledButtonTheme: const FilledButtonThemeData(style: button),
    outlinedButtonTheme: const OutlinedButtonThemeData(style: button),
  );
}

class Aixlarity extends StatefulWidget {
  final Session session;
  final Locale? initialLocale;
  const Aixlarity(this.session, {super.key, this.initialLocale});
  @override
  State<Aixlarity> createState() => _AixlarityState();
}

class _AixlarityState extends State<Aixlarity> with WidgetsBindingObserver {
  Locale? locale;
  static const zh = Locale.fromSubtags(languageCode: 'zh', scriptCode: 'Hant', countryCode: 'TW');
  static const en = Locale('en');
  bool obscured = false;
  @override
  void initState() {
    super.initState();
    locale = widget.initialLocale;
    WidgetsBinding.instance.addObserver(this);
    widget.session.start();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    final active = state == AppLifecycleState.resumed;
    widget.session.active(active);
    if (mounted) setState(() => obscured = !active);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    widget.session.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext c) => MaterialApp(
    title: 'Aixlarity',
    debugShowCheckedModeBanner: false,
    locale: locale,
    supportedLocales: const [en, zh],
    localeResolutionCallback: (locale, _) => locale?.languageCode == 'zh' ? zh : en,
    localizationsDelegates: GlobalMaterialLocalizations.delegates,
    theme: _theme(Brightness.light),
    darkTheme: _theme(Brightness.dark),
    builder: (c, child) => Stack(
      fit: StackFit.expand,
      children: [
        ExcludeSemantics(excluding: obscured, child: child!),
        if (obscured)
          ColoredBox(
            color: ink,
            child: Center(child: Image.asset('assets/mark.png', width: 76)),
          ),
      ],
    ),
    home: _Home(widget.session, (locale) => setState(() => this.locale = locale)),
  );
}

class _Home extends StatefulWidget {
  final Session session;
  final ValueChanged<Locale> change;
  const _Home(this.session, this.change);
  @override
  State<_Home> createState() => _HomeState();
}

class _HomeState extends State<_Home> {
  int tab = 0;
  final preview = Demo().devices.first;
  @override
  Widget build(BuildContext c) => ListenableBuilder(
    listenable: widget.session,
    builder: (c, _) {
      final s = widget.session;
      final chinese = Localizations.localeOf(c).languageCode == 'zh';
      final showTabs = s.ready && s.signedIn;
      return Scaffold(
        appBar: AppBar(
          title: Row(
            children: [
              ClipRRect(
                borderRadius: BorderRadius.circular(9),
                child: Image.asset('assets/mark.png', width: 32, height: 32, excludeFromSemantics: true),
              ),
              const SizedBox(width: 9),
              const Flexible(
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  child: Text(
                    'Aixlarity',
                    style: TextStyle(fontWeight: FontWeight.w800, letterSpacing: -.7),
                  ),
                ),
              ),
            ],
          ),
          actions: [
            if (showTabs && s.demo)
              TextButton(onPressed: () => s.end(), child: Text(c.t('結束示範', 'Exit demo'))),
            IconButton(
              tooltip: c.t('English', '繁體中文'),
              onPressed: () => widget.change(chinese ? _AixlarityState.en : _AixlarityState.zh),
              icon: const Icon(Icons.translate_rounded),
            ),
            const SizedBox(width: 8),
          ],
        ),
        bottomNavigationBar: !showTabs
            ? null
            : NavigationBar(
                selectedIndex: tab,
                onDestinationSelected: (value) => setState(() => tab = value),
                destinations: [
                  NavigationDestination(
                    icon: const Icon(Icons.space_dashboard_outlined),
                    selectedIcon: const Icon(Icons.space_dashboard),
                    label: c.t('總覽', 'Overview'),
                  ),
                  NavigationDestination(
                    icon: const Icon(Icons.devices_rounded),
                    label: c.t('裝置', 'Devices'),
                  ),
                  NavigationDestination(
                    icon: const Icon(Icons.person_outline_rounded),
                    selectedIcon: const Icon(Icons.person),
                    label: c.t('帳號', 'Account'),
                  ),
                ],
              ),
        body: !s.ready
            ? const Center(child: CircularProgressIndicator.adaptive())
            : showTabs
            ? tab == 2
                  ? AccountPage(s)
                  : Dashboard(
                      s,
                      key: ValueKey(tab),
                      links: tab == 1,
                      openLinks: () => setState(() => tab = 1),
                    )
            : PageBody(
                children: [
                  const SizedBox(height: 8),
                  Text(c.t('隨時掌握代理進度', 'Keep your agents in view'), style: c.text.headlineMedium),
                  const SizedBox(height: 8),
                  Text(
                    c.t(
                      '查看哪些工作已完成、哪些在等你。離開電腦，也能暫停執行。',
                      'See what’s done and what needs you. Pause work even when you’re away from your desk.',
                    ),
                    style: c.text.bodyLarge,
                  ),
                  const SizedBox(height: 20),
                  Text(
                    c.t('離線示範', 'Offline preview'),
                    style: c.text.labelLarge?.copyWith(color: c.colors.primary),
                  ),
                  const SizedBox(height: 8),
                  GoalCard(preview),
                  const SizedBox(height: 22),
                  if (s.error != null) Notice(c.message(s.error), urgent: true),
                  FilledButton.icon(
                    onPressed: () {
                      setState(() => tab = 0);
                      Navigator.push(c, MaterialPageRoute(builder: (_) => AccessPage(s)));
                    },
                    icon: const Icon(Icons.arrow_forward_rounded),
                    label: Text(c.t('免費註冊或登入', 'Sign up free or sign in')),
                  ),
                  const SizedBox(height: 10),
                  OutlinedButton.icon(
                    onPressed: () {
                      setState(() => tab = 0);
                      s.exercise();
                    },
                    icon: const Icon(Icons.play_circle_outline),
                    label: Text(c.t('離線試用，不用登入', 'Try demo without signing in')),
                  ),
                  const SizedBox(height: 10),
                  const Policies(),
                ],
              ),
      );
    },
  );
}
