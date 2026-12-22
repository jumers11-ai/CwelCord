# Discord Rust Client (MVP)

[![CI](https://github.com/jumers11-ai/CwelCord/actions/workflows/ci.yml/badge.svg)](https://github.com/jumers11-ai/CwelCord/actions/workflows/ci.yml)

Niezależny, nieoficjalny klient Discorda na Androida napisany w Ruście, z
natywnym UI w `egui`/`eframe`. To **nie jest** mod/wstrzyknięcie do oficjalnej
appki Discorda (jak np. projekt "Revenge") — to osobny program, który sam
rozmawia z API Discorda.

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
  app/    -- dc_app: UI w egui/eframe, działa na desktopie i (docelowo) Androidzie
    src/state.rs    Stan appki + most sync UI <-> async discord_core
    src/ui/         login.rs, sidebar.rs, chat.rs
    src/lib.rs      run() na desktop, android_main() na Androidzie
    src/main.rs     binarka desktopowa (do testów)
```

`discord_core` nie wie nic o UI ani o Androidzie — to zwykła biblioteka
Rust/Tokio, którą dało się skompilować i przetestować jednostkowo (patrz
`core/src/models_test.rs`) bez żadnego SDK Androida.

## Co działa (sprawdzone w tym środowisku)

- `cargo check`/`cargo build`/`cargo test` dla całego workspace przechodzą
  **na hoście** (Linux x86_64) — włącznie z linkowaniem całej binarki
  desktopowej.
- Ekran logowania w `egui` renderuje się poprawnie (zweryfikowane pod Xvfb +
  zrzut ekranu — patrz rozmowa).
- Testy jednostkowe parsowania JSON-a (User/Guild/Channel/Message) przechodzą.

Czego **nie dało się** przetestować w tym środowisku: prawdziwego logowania,
Gatewaya i pełnego przepływu login → serwery → kanały → wiadomości, bo
wymagałoby to prawdziwych danych logowania do czyjegoś konta Discord (a tego
celowo nie robię za nikogo) oraz realnego wyjścia sieciowego do
`discord.com`/`gateway.discord.gg`, którego ta piaskownica nie ma.

## Budowanie i testowanie na desktopie

```bash
cd discord-rust-client
cargo run -p dc_app --bin dc_app_desktop
```

To najszybszy sposób, żeby bez telefonu/emulatora sprawdzić UI i (jeśli
zaryzykujesz prawdziwe dane logowania) cały przepływ login → czat.

## CI (GitHub Actions)

`.github/workflows/ci.yml` uruchamia się przy każdym pushu/PR do `main` i ma
dwa zadania:

- **desktop** — `cargo fmt --check`, `cargo clippy -D warnings`,
  `cargo test -p discord_core` i build binarki desktopowej na `ubuntu-latest`.
  To dokładnie ten sam zestaw poleceń, który odpaliłem lokalnie przy pisaniu
  tego kodu, więc powinien przechodzić stabilnie.
- **android** — instaluje Android NDK (`nttld/setup-ndk`) i `cargo-apk`, po
  czym robi `cargo apk build` dla `aarch64-linux-android`, a gotowe APK
  wrzuca jako artefakt builda. To jest pierwsza realna weryfikacja wejścia
  `android_main` w `app/src/lib.rs` — w piaskownicy, w której pisałem ten
  kod, nie było Android NDK, więc ta ścieżka nie była testowana lokalnie.
  Zadanie ma `continue-on-error: true`, więc ewentualna niezgodność wersji
  `cargo-apk`/`android-activity` nie blokuje reszty CI — zobacz log joba,
  jeśli coś czerwone.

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

## Czego brakuje do pełnoprawnego klienta (świadome uproszczenia MVP)

- **Resume Gatewaya** po zerwaniu połączenia (op 6) — teraz po rozłączeniu
  trzeba połączyć się od nowa (nowa sesja).
- Kompresja payloadów Gatewaya (zlib-stream) — nieistotna przy małym ruchu,
  ale oficjalny klient jej używa.
- Więcej typów zdarzeń: edycje/usunięcia wiadomości, reakcje, DM-y, statusy
  "pisze...", obecność innych userów.
- Paginacja historii wiadomości (teraz pobierane jest tylko ostatnie 50).
- Renderowanie Discordowego markdownu, emoji, załączników/obrazków — teraz
  czat pokazuje czysty tekst.
- Awatary (teraz w pasku serwerów jest tylko inicjał nazwy).
- Trwałe przechowywanie tokenu (np. Android Keystore), żeby nie trzeba było
  logować się od nowa za każdym uruchomieniem.
- Lepsza obsługa błędów sieci (retry z backoffem zamiast zakończenia pętli).
- Powiadomienia push, gdy appka jest w tle.

To są jawne TODO, nie ukryte luki — projekt jest pomyślany jako solidny
szkielet (REST + Gateway + UI), który się kompiluje i działa, a nie gotowy
1:1 zamiennik oficjalnej appki.
