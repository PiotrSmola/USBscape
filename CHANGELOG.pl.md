# Historia zmian

Po angielsku: [CHANGELOG.md](CHANGELOG.md). Pierwsza liczba wersji to na razie 0. Druga rośnie, gdy przybywa funkcji, a trzecia przy poprawkach. Każda paczka ma własny numer, więc dwie różne nigdy nie nazywają się tak samo.

## 0.6.1 (2026-12-25)

**Naprawione**

- Program zamykał się po naciśnięciu Testuj ponownie przy nośniku, który miał już wykres. Pytanie przed testem i lupa na wykresie chciały w tej samej chwili tego samego obrazu pod swoim szkłem. To samo mogło się stać, gdy samouczek ruszał przy otwartej lupie na mapie.
- Błąd w rysowaniu jednego obrazu nie zamyka już programu.

## 0.6.0 (2026-12-25)

**Nowe**

- Linux: ikona w zasobniku, ze znaczkiem, gdy coś działa za wolno. Kliknięcie otwiera mały panel z prawdziwego szkła, które załamuje pulpit pod spodem. Menu wymienia każde urządzenie. W Waylandzie programy nie mogą ustawiać swoich okien, więc zamiast panelu jest menu i pełna mapa.
- Linux: powiadomienia w wyglądzie pulpitu, z przyciskiem, który prowadzi do urządzenia albo do jego testu.
- macOS: ikona na pasku menu z małym panelem pod nią oraz powiadomienia. W Docku program jest tylko wtedy, gdy ma otwarte okno.
- Linux i macOS: start razem z systemem, bez okna.
- Linux i macOS: ponowne uruchomienie pokazuje działający już program. Po aktualizacji stara kopia ustępuje miejsca nowej.
- Linux: jasny lub ciemny wygląd zgodny z pulpitem, tak samo jak ograniczenie animacji.

**Zmienione**

- Linux: okno korzysta z tej karty graficznej, która rysuje pulpit, a nie z najszybszej w komputerze.
- Linux i macOS: pół minuty po zamknięciu ostatniego okna pamięć wraca do systemu.

## 0.5.0 (2026-12-25)

**Nowe**

- Stan dysku (SMART): ocena w jednym zdaniu, pozostałe życie, temperatura, godziny pracy, ilość zapisanych danych i każdy atrybut z jego progami. Działa dla dysków SATA w obudowach i dysków NVMe za układami ASMedia, JMicron i Realtek. System pyta o zgodę administratora, a na dysku nic się nie zmienia. Znajdziesz to w Testy → Stan dysku albo przy dysku na mapie. W terminalu: `usbscape-cli health`.
- Karty pamięci. Karta w gnieździe komputera jest na mapie, a włożenie karty do czytnika zostaje zauważone. Widać jej rodzaj, klasę szybkości i datę produkcji, jeśli system je zna. Kartę można wysunąć bez odłączania czytnika.
- Więcej rodzajów urządzeń, każdy z nazwą i własnym modelem 3D: karty dźwiękowe, głośniki, instrumenty, Wi-Fi, grabbery wideo, skanery, tablety graficzne, monitory, klucze bezpieczeństwa, oświetlenie i wentylatory, czytniki i karty.
- W szerokim oknie kontrolery stoją obok siebie, więc mapa jest większa.

**Zmienione**

- Obrazy urządzeń zajmują sześć razy mniej miejsca.
- Głośniki i karty dźwiękowe też mają przycisk testu, a sam test nazywa się Dźwięk.

**Naprawione**

- W Linuksie i macOS dysk bez otwartej partycji jest rozpoznawany jako dysk.

## 0.4.0 (2026-12-24)

**Nowe**

- Testy peryferiów. Mysz: do 8000 raportów na sekundę, kliknięcia, dwukliki i przyciski, które klikają same. Klawiatura: każdy klawisz, ile działa naraz i ghosting. Obie: czas reakcji. Mikrofon: nagranie próbne z poziomem głosu i szumu. Słuchawki i głośniki: dźwięki od 20 Hz do 20 kHz, lewy i prawy kanał.
- Dwa porty, które są jednym gniazdem, można połączyć ręcznie i znowu rozdzielić.
- System plików każdego nośnika: NTFS, exFAT, FAT, ReFS, ext4, btrfs, XFS, F2FS, APFS, HFS+, LUKS, BitLocker i inne, także na partycjach, których system nie otwiera.
- Zapełnienie nośnika: pasek i wolne miejsce na mapie, w panelu i na liście testów, a w szczegółach dokładna liczba bajtów. Zmienia się na bieżąco podczas kopiowania.
- Otwieranie urządzenia lub portu w Menedżerze urządzeń Windows. W Linuksie ten sam przycisk otwiera jego folder systemowy.
- Licencje programu i wszystkich jego części oraz krótka instrukcja po polsku i angielsku w każdej paczce.
- Paczki dla Linuksa: `.deb`, `.rpm` i archiwum ze skryptem instalacji. Instalator dla macOS.

**Naprawione**

- Okno rysuje się od nowa tylko wtedy, gdy ruch myszy coś w nim zmienia. Wcześniej każdy raport myszy prosił o nowy obraz, do 8000 razy na sekundę, nawet gdy kursor był nad innym programem. Kartę graficzną ratowało tylko ograniczenie z wersji 0.3.2.
- Film pod szkłem kosztuje jeden obraz na każdą zmianę pulpitu zamiast dwóch.
- Mikrofony są osobnym rodzajem urządzeń i nie udają słuchawek.

## 0.3.3 (2026-12-24)

**Naprawione**

- Przy szkle ustawionym na automatyczne wersja 0.3.2 mogła zmienić je w matowe na ekranach szybszych niż 90 Hz. Program brał własne czekanie na ekran za powolne rysowanie.

## 0.3.2 (2026-12-24)

**Naprawione**

- Dużo mniej pracy dla karty graficznej. Szkło rysuje się od nowa tylko tam, gdzie coś się pod nim zmieniło, a nie przy każdym ruchu myszy. Przesuwanie okna przesuwa rozmyty pulpit, zamiast rozmywać go od nowa.
- Program rysuje na tej karcie graficznej, do której podłączony jest główny ekran. Wcześniej wybierał najsłabszą, czyli w komputerze stacjonarnym tę małą w procesorze.
- Na ekranach szybszych niż 90 Hz ruch nie kosztuje już dwa do czterech razy więcej. Pulpit pod szkłem jest rzadziej kopiowany.
- Cień panelu nie kończy się już prostą linią.

## 0.3.1 (2026-12-24)

**Naprawione**

- Panel otwiera się od razu. Jego okno, shadery i obrazy czekają gotowe w tle, zamiast powstawać przy każdym kliknięciu, a animacja rusza z pierwszym widocznym obrazem. Ceną jest pamięć: w zasobniku program trzyma swoje urządzenie graficzne.

## 0.3.0 (2026-12-24)

**Nowe**

- Samouczek przy pierwszym uruchomieniu. Od każdego objaśnienia biegnie kabel do miejsca, którego dotyczy. Można go powtórzyć w ustawieniach.
- Po aktualizacji program raz pokazuje, co się zmieniło od poprzedniej wersji, i wskazuje nowe miejsca. Lista zostaje w ustawieniach.

**Naprawione**

- Okno można przesuwać, powiększać, minimalizować i zamykać także wtedy, gdy program o coś pyta.

## 0.2.0 (2026-12-23)

**Nowe**

- Przeprojektowane okno z modelami urządzeń i gniazd.
- Thunderbolt i USB4: stacje dokujące z prędkością łącza oraz gniazda USB4 rozpoznane po układzie kontrolera.
- Jeden instalator, który instaluje, aktualizuje i naprawia. Zamyka działającą kopię, zachowuje ustawienia i ostrzega, zanim zastąpi nowszą wersję.
- Kontrolery z nazwą producenta.

**Naprawione**

- Panel nie miga już pusty przy otwieraniu.
- Klawiatury z makrami, na przykład HyperX Alloy Origins, nie są pokazywane jako myszy.
- Prąd w mA nazywa się deklarowany, bo nikt go nie mierzy. Przy telefonach jest napis „nie zmierzono”.
- Program nie radzi przełożyć urządzenia do portu, który może być tym samym gniazdem. Najpierw każe sprawdzić kabel.
- Hub jest wolny dopiero wtedy, gdy któreś urządzenie w nim potrzebuje więcej.
- Port nazwany przez właściciela USB-C jest rysowany jako USB-C.

## 0.1.0 (2026-12-22)

Pierwsze wersje do testów.
