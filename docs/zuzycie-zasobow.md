# Zużycie zasobów

Pomiar z 22 grudnia 2026, Windows na GitHub Actions, wersja release. „Przed” to `main` sprzed przebudowy okna, „po” to gałąź z nowym wyglądem. Obie zmierzył ten sam skrypt, `packaging/measure.ps1`.

**Najważniejsze zastrzeżenie:** ta maszyna nie ma karty graficznej, więc każdą klatkę liczy procesor. Na zwykłym komputerze robi to karta. Liczby dla szkła w ruchu są więc górną granicą, a nie tym, co zobaczysz u siebie. Pamięć i spoczynek w zasobniku są miarodajne.

**Od wersji 0.3.1 zasobnik wygląda inaczej:** panel czeka gotowy w tle, żeby otwierał się od razu. Procesor dalej stoi na 0%, ale karta graficzna i jej pamięć nie są już zwalniane. Poniższe 2–12 MB w zasobniku dotyczą starszych wersji. Teraz będzie to ok. 125 MB, tyle pokazał Menedżer zadań tuż po zamknięciu panelu na komputerze z Windows 11.

**Wersja 0.6.0 nie kosztuje więcej niż 0.5.0**, mimo ikony w zasobniku, panelu i powiadomień w Linuksie. Średnia z dwóch prób:

| Sytuacja (Linux, bez karty graficznej) | 0.5.0 | 0.6.0 |
| --- | ---: | ---: |
| Mapa, nic się nie rusza | 0% rdzenia | 0% rdzenia |
| Kursor nad innym programem | 0% rdzenia | 0% rdzenia |
| Kursor krąży nad pustym miejscem mapy | 30% rdzenia | 31% rdzenia |
| Kursor jeździ po całym oknie | 110% rdzenia | 113% rdzenia |
| Pamięć z otwartą mapą | 167 MB | 166 MB |
| Sam zasobnik, bez okna | nie było | 0% rdzenia, 17 MB |
| Panel otwarty, nic się nie rusza | nie było | 0% rdzenia |
| Program na dysku (Linux) | 18,7 MB | 20,4 MB |
| Program na dysku (Windows) | 13,6 MB | 13,6 MB |

W Linuksie panel nie czeka w tle jak na Windows, tylko powstaje po kliknięciu. Bez karty graficznej trwa to ok. ćwierć sekundy, a za to w zasobniku program prawie nic nie zajmuje. Pół minuty po zamknięciu okna oddaje pamięć systemowi. Na macOS nic jeszcze nie zmierzono.

**Wersja 0.5.0 nie kosztuje więcej niż 0.4.0**, mimo stanu dysków, kart pamięci i nowych modeli urządzeń. Ten sam pomiar co niżej, średnia z dwóch prób:

| Sytuacja (Linux, bez karty graficznej) | 0.4.0 | 0.5.0 |
| --- | ---: | ---: |
| Mapa, nic się nie rusza | 0% rdzenia | 0% rdzenia |
| Kursor nad innym programem | 0% rdzenia | 0% rdzenia |
| Kursor krąży nad pustym miejscem mapy | 31% rdzenia | 31% rdzenia |
| Kursor jeździ po całym oknie | 133% rdzenia | 115% rdzenia |
| Pamięć z otwartą mapą | 139 MB | 140 MB |
| Program na dysku (Windows) | 14,5 MB | 13,6 MB |
| Instalator (Windows) | 7,6 MB | 6,4 MB |

Stan dysku program czyta tylko po kliknięciu, nigdy sam. Włożoną kartę sprawdza co trzy sekundy, i to jedynie wtedy, gdy w komputerze jest czytnik.

**Od wersji 0.4.0 ruch myszy prawie nic nie kosztuje.** Biblioteka okna prosiła o nowy obraz po każdym raporcie myszy, a mysz do gier wysyła ich do 8000 na sekundę. Teraz przechodzą tylko te ruchy, które coś w oknie zmieniają. Pomiar z 25 grudnia 2026, okno 1024 × 640 bez szkła, 4 rdzenie, wszystko rysuje procesor:

| Sytuacja | 0.3.3 | 0.4.0 |
| --- | ---: | ---: |
| Mapa, nic się nie rusza (Linux) | 0% rdzenia | 0% rdzenia |
| Kursor krąży nad pustym miejscem mapy (Linux) | 245% rdzenia | 29% rdzenia |
| Kursor jeździ po całym oknie (Linux) | 247% rdzenia | 135% rdzenia |
| Panel na ekranie po kliknięciu w zasobniku (Windows w Wine) | 6 ms | 6 ms |
| Okno na ekranie po starcie (Linux) | ok. 0,2 s | ok. 0,2 s |
| Pamięć z otwartą mapą (Linux) | 139 MB | 140 MB |

Z karty graficznej korzysta zwykły komputer, więc tam te liczby są dużo niższe. Procesorowi zostaje wtedy poniżej 1 ms na obraz (test `cost_of_a_frame`). Na prawdziwej karcie jeszcze tego nie zmierzono.

Dwie inne próby w Wine: test myszy rysuje ok. 30 obrazów na sekundę, bez względu na liczbę raportów, a zalew kilku tysięcy raportów na sekundę podniósł zużycie procesora o ok. 1% rdzenia.

**Od wersji 0.3.2 szkło kosztuje mniej.** Czas jednej klatki okna 1360 × 850, liczony w całości na procesorze (4 rdzenie, test `cost_of_a_frame`):

| Sytuacja | Przed | Po |
| --- | ---: | ---: |
| Mapa, ruch myszy | 46 ms | 22 ms |
| Mapa, przesuwanie okna | 55 ms | 34 ms |
| Mapa, przesuwanie okna, przezroczystość 0% | 44 ms | 23 ms |
| Mapa, zmienia się pulpit pod spodem | 55 ms | 50 ms |
| Panel, ponowne rysowanie | 30 ms | 18 ms |

To samo okno całkiem bez szkła potrzebuje tu ok. 15 ms, panel ok. 10 ms. Na prawdziwej karcie graficznej tego jeszcze nie zmierzono, proporcje mogą tam być inne. Poniższe pomiary są starsze.

## Wnioski

- **W zasobniku program nic nie kosztuje.** Procesor 0%, ok. 12 MB pamięci po starcie, a 33 s po zamknięciu okna Windows trzyma w pamięci ok. 2 MB.
- **Pamięć nie ucieka.** Po 15 otwarciach panelu zostaje 11 MB pamięci prywatnej, tyle samo co po pierwszym.
- **Nowy wygląd kosztuje kilka–kilkanaście MB** przy otwartym oknie i 1,6 MB w pliku exe. W pliku to dokładnie obrazki urządzeń, w pamięci zapewne też głównie one.
- **Nieruchome okno nie rysuje.** Zużycie 1–1,3% rdzenia przy szkle to podglądanie pulpitu pod oknem, bez szkła jest 0%.
- **Ruch jest najdroższy.** Film pod szkłem lub ruch myszy zajmuje tu 1,6–1,8 rdzenia, przed zmianą podobnie. Podgląd pulpitu miał wtedy limit ok. 33 klatek na sekundę. Od wersji 0.3.2 to najwyżej 20 dla panelu i 10 dla okna, które stoi w miejscu.

## Procesor, w procentach jednego rdzenia

| Sytuacja | Szkło, przed | Szkło, po | Bez szkła, przed | Bez szkła, po |
| --- | ---: | ---: | ---: | ---: |
| W zasobniku | 0 | 0 | 0 | 0 |
| Panel, nic się nie dzieje | 0,3 | 0,8 | 0 | 0 |
| Panel, film pod spodem | 168 | 167 | 0 | 0 |
| Mapa, nic się nie dzieje | 1,3 | 1,3 | 0 | 0 |
| Mapa, film pod spodem | 140 | 166 | 0 | 0 |
| Mapa, ruch myszy | 165 | 175 | 169 | 176 |
| Test prędkości, nic się nie dzieje | 1,2 | 1,1 | 0 | 0 |

## Pamięć w użyciu (working set), MB

| Sytuacja | Szkło, przed | Szkło, po | Bez szkła, przed | Bez szkła, po |
| --- | ---: | ---: | ---: | ---: |
| W zasobniku po starcie | 11,8 | 11,8 | 11,7 | 11,8 |
| Panel | 83 | 85 | 64 | 67 |
| Mapa | 93 | 106 | 66 | 73 |
| Mapa, film pod spodem | 117 | 126 | 66 | 72 |
| Test prędkości | 106 | 111 | 68 | 72 |
| 33 s po zamknięciu | 1,5 | 1,5 | 1,8 | 2,2 |

## Otwieranie i rozmiar

| | Przed | Po |
| --- | ---: | ---: |
| Panel, szkło / bez szkła | 3,3 s / 1,2 s | 3,5 s / 1,9 s |
| Okno, szkło / bez szkła | 3,6 s / 2,0 s | 4,2 s / 2,1 s |
| Plik exe | 13,2 MB | 14,9 MB |

Czasy obejmują szukanie okna przez skrypt i rysowanie na procesorze. Nadają się do porównania „przed” i „po”, nie do oceny szybkości na zwykłym komputerze.

## Czego ten pomiar nie mówi

Każda wersja była mierzona raz, więc różnice rzędu kilku procent mogą być przypadkiem. Nie ma tu zużycia karty graficznej ani baterii. Obsługa Thunderbolt doszła po tym pomiarze.

Jeśli laptop zwalnia, w ustawieniach wybierz **Szkło: Wyłączone**.

## Jak powtórzyć

Na dowolnym Windowsie, nie ruszając myszy przez ok. 10 minut:

```powershell
./packaging/measure.ps1 -Exe dist/USBscape.exe -Out wynik
```

Na GitHubie: uruchom ręcznie workflow „USBscape Windows”. Liczby są w dzienniku i w `measure.csv` w artefakcie `UI-screenshots`.
