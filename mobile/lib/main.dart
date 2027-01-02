import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'access.dart';
import 'account.dart';
import 'common.dart';
import 'dashboard.dart';
import 'compose.dart';
import 'request_draft.dart';
import 'welcome.dart';
import 'relay.dart';
import 'session.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final vault = SecureVault();
  final preferred = await vault.language();
  runApp(
    Aixlarity(
      Session(Relay(), vault),
      initialLocale: switch (preferred) {
        'zh' => _AixlarityState.zh,
        'en' => _AixlarityState.en,
        _ => null,
      },
      saveLanguage: vault.setLanguage,
    ),
  );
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
  final ValueChanged<String>? saveLanguage;
  const Aixlarity(this.session, {super.key, this.initialLocale, this.saveLanguage});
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
    home: _Home(widget.session, (locale) {
      setState(() => this.locale = locale);
      widget.saveLanguage?.call(locale.languageCode);
    }),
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
  late final RequestDraft draft;
  late bool signedIn;

  @override
  void initState() {
    super.initState();
    draft = RequestDraft(widget.session);
    signedIn = widget.session.signedIn;
    widget.session.addListener(_sessionChanged);
  }

  void _sessionChanged() {
    if (widget.session.signedIn == signedIn) return;
    signedIn = widget.session.signedIn;
    if (!signedIn) {
      // Sheets and dialogs have their own routes. Rebuilding the welcome
      // screen alone leaves a previous account's private preview visible.
      tab = 0;
      Navigator.of(context).popUntil((route) => route.isFirst);
    }
  }

  @override
  void dispose() {
    widget.session.removeListener(_sessionChanged);
    draft.dispose();
    super.dispose();
  }

  void to(int index) {
    draft.focus.unfocus();
    setState(() => tab = index);
  }

  Widget _work(BuildContext c, Session s, bool signedIn) {
    if (signedIn && tab == 2) return AccountPage(s);
    if (signedIn && tab == 1) {
      return Dashboard(
        s,
        key: const ValueKey(1),
        links: true,
        openLinks: () => to(1),
        openPlans: () => to(2),
      );
    }
    // Read above Scaffold. Its resized body already consumes the keyboard inset.
    final editing = MediaQuery.viewInsetsOf(c).bottom > 0;
    return LayoutBuilder(
      builder: (c, box) {
        return Column(
          children: [
            Expanded(
              child: signedIn
                  ? Dashboard(
                      s,
                      key: const ValueKey(0),
                      links: false,
                      openLinks: () => to(1),
                      openPlans: () => to(2),
                    )
                  : ListenableBuilder(
                      listenable: draft.focus,
                      builder: (c, _) => Welcome(
                        draft,
                        editing: editing,
                        login: () {
                          to(0);
                          Navigator.push(c, MaterialPageRoute(builder: (_) => AccessPage(s)));
                        },
                      ),
                    ),
            ),
            ConstrainedBox(
              constraints: BoxConstraints(maxHeight: box.maxHeight * (editing ? 1 : 0.55)),
              child: SingleChildScrollView(
                reverse: true,
                primary: false,
                child: SafeArea(
                  top: false,
                  bottom: !signedIn || editing,
                  child: GoalComposer(
                    draft,
                    availableHeight: box.maxHeight,
                    openLinks: () => to(1),
                    demo: () {
                      to(0);
                      s.exercise();
                    },
                  ),
                ),
              ),
            ),
          ],
        );
      },
    );
  }

  @override
  Widget build(BuildContext c) => ListenableBuilder(
    listenable: widget.session,
    builder: (c, _) {
      final s = widget.session;
      final chinese = Localizations.localeOf(c).languageCode == 'zh';
      final showTabs = s.ready && s.signedIn;
      return Scaffold(
        appBar: AppBar(
          toolbarHeight: MediaQuery.viewInsetsOf(c).bottom > 0 && MediaQuery.sizeOf(c).height < 500
              ? 44
              : null,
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
                  child: Text('Aixlarity', style: TextStyle(fontWeight: FontWeight.w800, letterSpacing: -.7)),
                ),
              ),
            ],
          ),
          actions: [
            if (MediaQuery.viewInsetsOf(c).bottom > 0 && (!showTabs || tab == 0))
              IconButton(
                tooltip: c.t('收起鍵盤', 'Hide keyboard'),
                icon: const Icon(Icons.keyboard_hide_outlined),
                onPressed: draft.focus.unfocus,
              )
            else if (!showTabs)
              IconButton(
                tooltip: c.t('隱私權與服務條款', 'Privacy and terms'),
                icon: const Icon(Icons.shield_outlined),
                onPressed: () => showModalBottomSheet<void>(
                  context: c,
                  showDragHandle: true,
                  useSafeArea: true,
                  isScrollControlled: true,
                  builder: (c) => SafeArea(
                    child: SingleChildScrollView(
                      padding: const EdgeInsets.fromLTRB(22, 0, 22, 22),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Text(c.t('你的需求留在哪裡？', 'Where does your request go?'), style: c.text.titleLarge),
                          const SizedBox(height: 12),
                          Text(
                            c.t(
                              '預覽只在這支手機上進行。使用 Pro 交辦時，需求會加密轉送到你授權的電腦，30 秒內有效。電腦的 AI 工具可能將內容傳給服務商。',
                              'Previews stay on this phone. Pro requests travel encrypted to your authorized desktop and expire after 30 seconds. AI tools on the desktop may share content with their provider.',
                            ),
                          ),
                          const SizedBox(height: 12),
                          const Policies(),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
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
        bottomNavigationBar: !showTabs || MediaQuery.viewInsetsOf(c).bottom > 0
            ? null
            : NavigationBar(
                selectedIndex: tab,
                onDestinationSelected: to,
                destinations: [
                  NavigationDestination(
                    icon: const Icon(Icons.space_dashboard_outlined),
                    selectedIcon: const Icon(Icons.space_dashboard),
                    label: c.t('總覽', 'Overview'),
                  ),
                  NavigationDestination(icon: const Icon(Icons.devices_rounded), label: c.t('裝置', 'Devices')),
                  NavigationDestination(
                    icon: const Icon(Icons.person_outline_rounded),
                    selectedIcon: const Icon(Icons.person),
                    label: c.t('帳號', 'Account'),
                  ),
                ],
              ),
        body: !s.ready ? const Center(child: CircularProgressIndicator.adaptive()) : _work(c, s, showTabs),
      );
    },
  );
}
