# CwelCord

[![CI](https://github.com/jumers11-ai/CwelCord/actions/workflows/ci.yml/badge.svg)](https://github.com/jumers11-ai/CwelCord/actions/workflows/ci.yml)

Niezależny, nieoficjalny klient Discorda **tylko na Androida** (aplikacja
mobilna, bez wersji desktopowej), napisany w Ruście z natywnym UI w
`egui`/`eframe`. To **nie jest** mod/wstrzyknięcie do oficjalnej appki
Discorda (jak np. projekt "Revenge") — to osobny program, który sam rozmawia
z API Discorda.

## ⚠️ Zanim zaczniesz: ryzyko ToS

Ten klient loguje się na **zwykłe konto użytkownika** (e-mail/telefon +
hasło), tak jak robi to oficjalna appka — a nie jako bot przez Bot API.
Discord nazywa to "self-botem"/nieoficjalnym klientem i **zabrania tego w
regulaminie**. W praktyce oznacza to:

- Discord może zażądać captchy przy logowaniu z nietypowego klienta — ten
  program **nie próbuje jej obchodzić** (patrz `Error::CaptchaRequired` w
  `core/src/rest.rs`); jedyne wyjście to zalogować się raz w oficjalnej
  appce/przeglądarce, co zwykle czyści flagę na jakiś czas.
- Konto może zostać ograniczone lub zbanowane za korzystanie z
  nieoficjalnego klienta — to ryzyko właściciela konta, nie tego kodu.
- Jeśli zależy Ci na pełnej zgodności z ToS, dużo bezpieczniejsza (i
  prostsza technicznie) jest wersja na **tokenie bota** — kod jest tak
  napisany, że `RestClient::with_token("Bot TWÓJ_TOKEN")` + Gateway
  działają tak samo, zmienia się tylko nagłówek `Authorization`.

## Architektura

```
discord-rust-client/
  core/   -- discord_core: logika niezależna od platformy
    src/rest.rs     REST API (login, MFA, guilds, channels, messages, send)
    src/gateway.rs  WebSocket Gateway (Identify, heartbeat, dispatch)
    src/models.rs   Typy: User, Guild, Channel, Message
    src/error.rs    Typ błędów
  app/    -- dc_app: UI w egui/eframe, cdylib budowany wyłącznie pod Androida
    src/state.rs    Stan appki + most sync UI <-> async discord_core
    src/ui/         login.rs, sidebar.rs, chat.rs
    src/lib.rs      android_main() -- jedyny entry point, bez wersji desktopowej
```

`discord_core` nie wie nic o UI ani o Androidzie — to zwykła biblioteka
Rust/Tokio, którą dało się skompilować i przetestować jednostkowo (patrz
`core/src/models_test.rs`) bez żadnego SDK Androida. `dc_app` celowo nie ma
żadnego binarnego entry pointu poza Androidem — `android_main` w
`src/lib.rs` zostaje za `#[cfg(target_os = "android")]` tylko po to, żeby
`cargo check -p dc_app` na zwykłym hoście dalej działał przy codziennej
pracy nad UI; to nie jest tryb do uruchamiania, nigdy nie było (i nie
będzie) binarki desktopowej w tym repo.

## Co działa (sprawdzone w tym środowisku)

- `cargo check`/`cargo test` dla `discord_core` i `cargo check -p dc_app`
  (samo sprawdzenie typów UI na hoście, bez linkowania Androida) przechodzą
  **na hoście** (Linux x86_64) w tej piaskownicy.
- Testy jednostkowe parsowania JSON-a (User/Guild/Channel/Message) przechodzą.
- Realna kompilacja Androida (`cargo apk build` pod NDK) jest weryfikowana
  przez CI na GitHubie — patrz niżej.

Czego **nie dało się** przetestować w tym środowisku (brak Android NDK i
brak prawdziwego konta Discord do testów): prawdziwego logowania, Gatewaya,
pełnego przepływu login → serwery → kanały → wiadomości, oraz wizualnego
sprawdzenia UI (nie ma tu urządzenia/emulatora Android ani przeglądarki do
podejrzenia ekranu).

## CI (GitHub Actions)

`.github/workflows/ci.yml` uruchamia się przy każdym pushu/PR do `main` i ma
jedno zadanie, celowo — produktem jest wyłącznie klient na Androida, więc CI
nic poza nim nie buduje:

- **android** — instaluje Android NDK (`nttld/setup-ndk`) i `cargo-apk`, po
  czym robi `cargo apk build` dla `aarch64-linux-android`, a gotowe APK
  wrzuca jako artefakt builda. To jest pierwsza realna weryfikacja wejścia
  `android_main` w `app/src/lib.rs` — w piaskownicy, w której pisałem ten
  kod, nie było Android NDK, więc ta ścieżka nie była testowana lokalnie.
  Po pierwszych realnych uruchomieniach poprawiłem tu dwie rzeczy, które
  wyszły dopiero na żywym CI: brakującą platformę SDK `android-30` (obraz
  `ubuntu-latest` jej nie ma domyślnie) oraz brakującą cargo-feature
  `android-native-activity` w `eframe` (bez niej `NativeOptions` nie ma pola
  `android_app`, więc `android_main` się nie kompilował). Sprawdź aktualny
  status w zakładce Actions repo — to jedyne realne źródło prawdy o tym, czy
  APK się buduje.

## Budowanie APK na Androida

Tego **nie dało się zweryfikować w tej piaskownicy** (brak Android
NDK/SDK) — poniższe kroki trzeba wykonać na własnej maszynie:

1. Zainstaluj Android SDK + NDK (np. przez Android Studio) i Rust targety:
   ```bash
   rustup target add aarch64-linux-android armv7-linux-androideabi
   cargo install cargo-apk
   ```
2. Ustaw zmienne środowiskowe `ANDROID_HOME` i `ANDROID_NDK_HOME` zgodnie z
   Twoją instalacją SDK.
3. Zbuduj i zainstaluj na podłączonym urządzeniu/emulatorze:
   ```bash
   cd app
   cargo apk run --release
   ```
4. `cargo-apk` czyta metadane z `app/Cargo.toml` (`[package.metadata.android]`
   — warto dodać sekcję z uprawnieniem `android.permission.INTERNET`, bez
   tego Gateway/REST nie będą miały dostępu do sieci na urządzeniu).

API `eframe`/`android-activity` zmienia się między wersjami, więc jeśli
`cargo apk build` zgłosi niezgodność typów w `android_main` w `app/src/lib.rs`,
sprawdź aktualny szablon na stronie `eframe` dla Androida i dopasuj sygnaturę
— logika w `state.rs`/`ui/` zostaje bez zmian, to kwestia samego entry pointu.

## Funkcje

- Logowanie (e-mail/telefon + hasło, TOTP), token zapamiętany w prywatnej
  pamięci appki; wylogowanie.
- Lista serwerów i kanałów tekstowych, osobny ekran czatu, plakietki
  nieprzeczytanych (liczone od startu sesji), awatary i ikony z CDN Discorda.
- Wiadomości na żywo (Gateway z automatycznym ponownym łączeniem), markdown
  Discorda, załączniki-obrazki, odpowiadanie, edycja, usuwanie, reakcje,
  „ktoś pisze…”.
- Ping Gatewaya (pomiar z heartbeatów) i status użytkownika.
- **Ekran rozmowy głosowej/wideo to tylko makieta** — bez dźwięku i obrazu.

Jeśli Discord odpowie kodem 40002, konto wymaga weryfikacji w oficjalnej
aplikacji; klient tego nie obchodzi.

## Czego brakuje

- Prawdziwe rozmowy głosowe i wideo (osobna brama głosowa, UDP, Opus,
  szyfrowanie DAVE, kamera/mikrofon na Androidzie) — to największy kawałek
  pracy i nie wiadomo, czy da się go zrobić bez oficjalnego wsparcia.
- Resume Gatewaya (op 6), lista członków kanału, DM-y i znajomi, wysyłanie
  plików, paginacja historii, spoilery i własne emoji jako obrazki.
- Token jest w zwykłym pliku w prywatnej pamięci appki, nie w Android
  Keystore.
- Powiadomienia push w tle.
