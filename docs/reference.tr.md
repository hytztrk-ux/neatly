# neatly başvuru belgesi

[English](reference.md) · [README’ye dön](../README.tr.md)

İçindekiler: [Kurallar nasıl çalışır](#kurallar-nasıl-çalışır) · [Kural başvurusu](#kural-başvurusu) · [Tarifler](#tarifler) · [İzleme modu ve oturum açılışında başlatma](#i̇zleme-modu-ve-oturum-açılışında-başlatma) · [Komut satırı başvurusu](#komut-satırı-başvurusu)

## Kurallar nasıl çalışır

- Bir ayar dosyasında isteğe bağlı bir `[settings]` bölümü ve istediğiniz kadar
  `[[rule]]` tablosu bulunur.
- Her kural bir veya daha fazla **kaynak klasör**, bazı **filtreler** ve tam olarak bir
  **eylem** belirtir.
- Kurallar **yukarıdan aşağıya denenir; bir dosyaya uyan ilk kural kazanır.** Sonraki
  kurallar o dosyayı hiç görmez. Dosyaları korumak için en üste `action = "skip"` olan bir
  kural koyun.
- Bir kuraldaki **tüm filtreler uymalıdır** (VE). `extensions` ve `kinds` listelerinin
  içinde ise herhangi bir öğenin uyması yeterlidir (VEYA). Filtresi olmayan bir kural,
  kaynaklarındaki her dosyaya uyar.
- neatly yalnızca normal **dosyalarla** ilgilenir. Klasörler asla taşınmaz; sembolik
  bağlantılar asla izlenmez ve onlara dokunulmaz.
- Gizli dosyalar (adı `.` ile başlayanlar), sistem dosyaları (`desktop.ini`, `Thumbs.db`,
  `.DS_Store`), Office kilit dosyaları (`~$...`) ve hâlâ inmekte olan dosyalar
  (`.crdownload`, `.part`, `.partial`, `.download`, `.tmp`, ...) her zaman yok sayılır.

## Kural başvurusu

### `[settings]`

| Anahtar             | Varsayılan                | Anlamı |
|---------------------|---------------------------|--------|
| `journal_dir`       | sistemin veri klasörü     | Geri alma günlüklerinin yazıldığı yer. `~` ve değişkenler kullanılabilir. |
| `settle_seconds`    | `3`                       | `watch`, yeni bir dosya bu süre boyunca değişmeyene kadar bekler. |
| `include_hidden`    | `false`                   | Gizli dosyaları da işler ve gizli klasörlerin içine de bakar. |
| `ignore_extensions` | `[]`                      | Yok sayılacak ek uzantılar, örn. `["torrent"]`. |

### `[[rule]]`

| Anahtar        | Tür / örnek                             | Anlamı |
|----------------|-----------------------------------------|--------|
| `name`         | `"Faturalar"`                           | Zorunlu ve benzersiz (büyük/küçük harf fark etmez). Planlarda ve günlüklerde görünür. |
| `enabled`      | `true`                                  | `false` yapılırsa kural dosyada kalır ama yok sayılır. |
| `sources`      | `["~/Downloads", "$DATA/gelen"]`        | Zorunlu. Mutlak klasör yolları; `~`, `$VAR`, `${VAR}` ve `%VAR%` açılır. |
| `recursive`    | `false`                                 | Alt klasörlere de bakar. |
| `max_depth`    | `2`                                     | `recursive` ile: 1 = yalnızca klasörün kendisi, 2 = bir alt seviye, ... |
| `extensions`   | `["pdf", "tar.gz"]`                     | Dosya adı bunlardan biriyle bitmeli (büyük/küçük harf fark etmez, nokta isteğe bağlı). |
| `kinds`        | `["images", "documents"]`               | Tür grupları, aşağıya bakın. |
| `name_glob`    | `"*fatura*"`                            | Dosya adı üzerinde glob deseni, büyük/küçük harf duyarsız (`*`, `?`, `[abc]`, `{a,b}`). |
| `name_regex`   | `"(?i)^(fatura\|invoice)"`              | [Rust regex](https://docs.rs/regex/latest/regex/#syntax); dosya adının herhangi bir yerinde aranır. `(?i)` eklemezseniz büyük/küçük harfe duyarlıdır. |
| `size_min`     | `"10MB"`                                | En az bu boyutta (dahil). |
| `size_max`     | `"1.5GiB"`                              | En fazla bu boyutta (dahil). |
| `older_than`   | `"30d"`                                 | Dosya tarihi en az bu kadar önce. |
| `newer_than`   | `"2h"`                                  | Dosya tarihi bundan daha yakın. |
| `date_field`   | `"modified"` veya `"created"`           | Yaş filtrelerinin **ve** tarih yer tutucularının kullandığı tarih (değiştirilme ya da oluşturulma). Varsayılan `modified`. |
| `action`       | `"move"`                                | `move` (taşı), `copy` (kopyala), `rename` (yeniden adlandır), `trash` (çöpe at), `delete` (kalıcı sil) veya `skip` (atla). |
| `destination`  | `"~/Documents/Faturalar/{year}"`        | `move` ve `copy` için hedef klasör şablonu. Göreli yollar, dosyanın bulunduğu kaynak klasörün içinde çözülür. |
| `rename_to`    | `"{date}_{name}.{ext}"`                 | `rename` için yeni dosya adı; `move` ve `copy` için isteğe bağlı. `/` veya `\` içeremez. |
| `on_conflict`  | `"rename"`                              | Hedef zaten varsa: `rename`, `skip` veya `overwrite`. |
| `allow_delete` | `false`                                 | `action = "delete"` için `true` olmalıdır. |

Bilinmeyen anahtarlar hata sayılır; böylece `olderthan` gibi bir yazım hatası sessizce yok
sayılmaz, `neatly validate` tarafından bildirilir.

### Eylemler

| Eylem    | Ne olur | Geri alma |
|----------|---------|-----------|
| `move`   | Dosyayı `destination` klasörüne taşır (`rename_to` verilmişse adını da değiştirir). Eksik klasörler oluşturulur. Farklı diskler arasında da çalışır (kopyalar, sonra siler). | Geri taşınır; neatly'nin oluşturduğu klasörler boşsa silinir. |
| `copy`   | `destination` klasörüne kopyalar; asıl dosya yerinde kalır. Değiştirilme zamanı korunur. | Kopya silinir (yalnızca hâlâ aslıyla aynı boyuttaysa). |
| `rename` | Dosyayı kendi klasöründe `rename_to` ile yeniden adlandırır. | Eski adına döndürülür. |
| `trash`  | Dosyayı sistemin çöp kutusuna gönderir. | Bildirilir; dosyayı çöp kutusundan geri yükleyin. |
| `delete` | Kalıcı olarak siler. `allow_delete = true` gerektirir. | Mümkün değildir. |
| `skip`   | Dosyaya dokunmaz ve sonraki kuralların da dokunmasını engeller. | Geri alınacak bir şey yoktur. |

### Çakışma politikaları (`on_conflict`)

| Politika    | Davranış |
|-------------|----------|
| `rename`    | Varsayılan. Boş bir numaralı ad kullanır: `rapor (1).pdf`, `rapor (2).pdf`, ... Aynı çalıştırmadaki iki dosya aynı ada düşecekse de kullanılır. |
| `skip`      | Dosya olduğu yerde kalır. |
| `overwrite` | Hedefteki mevcut dosya **önce çöp kutusuna gönderilir**, sonra yerine yenisi konur. Asla doğrudan silinmez. Mevcut öğe bir klasörse neatly numaralı bir ad kullanır. |

Çakışmalar plan sırasında denetlenir ve her dosya işlenmeden hemen önce yeniden
denetlenir; çünkü arada bir şey değişmiş olabilir.

### Şablonlar

`destination` ve `rename_to` yer tutucular içerebilir:

| Yer tutucu   | Örnek           | Not |
|--------------|-----------------|-----|
| `{year}`     | `2026`          | Dosyanın tarihinden (`date_field`), yerel saatle. |
| `{month}`    | `03`            | İki hane. |
| `{day}`      | `07`            | İki hane. |
| `{hour}`     | `09`            | İki hane, 24 saat. |
| `{minute}`   | `05`            | İki hane. |
| `{date}`     | `2026-03-07`    | |
| `{name}`     | `Fatura Mart`   | Son uzantı olmadan dosya adı. |
| `{ext}`      | `pdf`           | Noktasız son uzantı, yazıldığı gibi. Yoksa boştur (sondaki `.` o zaman atılır). |
| `{filename}` | `Fatura Mart.pdf` | |
| `{kind}`     | `documents`     | Tür grubu ya da `other`. |
| `{rule}`     | `Faturalar`     | Kuralın adı. |

Süslü parantezin kendisi için `{{` ve `}}` yazın. Değerler, asla yol ayırıcısı
ekleyemeyecek şekilde temizlenir: adı `a/b` olan bir kuralda `{rule}`, `a_b` olur.
Bilinmeyen yer tutucuları `neatly validate` bildirir.

### Boyutlar ve süreler

- **Boyutlar:** `500`, `500B`, `10KB`, `25MB`, `2GB`, `1TB` ondalıktır (1 KB = 1000 bayt);
  `KiB`, `MiB`, `GiB`, `TiB` ikiliktir (1 KiB = 1024 bayt). Büyük/küçük harf fark etmez,
  ondalık sayı kullanılabilir (`1.5GB`).
- **Süreler:** birimli bir sayı, birleştirilebilir: `45s`, `90m` veya `90min`, `12h`,
  `30d`, `2w`, `6mo` (her biri 30 gün), `1y` (365 gün), `1d12h`. Birim zorunludur.

### Tür grupları

| Tür          | Uzantılar |
|--------------|-----------|
| `images`     | jpg jpeg png gif bmp webp tif tiff heic heif avif svg ico raw cr2 cr3 nef arw dng orf rw2 psd xcf |
| `documents`  | pdf doc docx odt rtf txt md xls xlsx ods csv ppt pptx odp epub mobi pages numbers key tex xps |
| `archives`   | zip rar 7z tar gz tgz bz2 tbz2 xz txz zst lz lzma cab iso |
| `installers` | exe msi msix msixbundle appx appxbundle dmg pkg mpkg deb rpm appimage flatpakref snap apk aab |
| `audio`      | mp3 wav flac aac ogg oga opus m4a wma aif aiff alac mid midi amr |
| `video`      | mp4 m4v mkv mov avi webm wmv flv mpg mpeg 3gp ogv vob |

Türler yalnızca uzantıya göre belirlenir; dosya içeriğine bakılmaz.

## Tarifler

Tam ve açıklamalı bir örnek [`neatly.example.toml`](../neatly.example.toml) dosyasındadır
(`neatly init` komutunun yazdığı dosyanın aynısı).

**Faturalar yıllara göre klasörlere**

```toml
[[rule]]
name = "Faturalar"
sources = ["~/Downloads"]
kinds = ["documents"]
name_regex = "(?i)(invoice|receipt|fatura|makbuz|dekont)"
action = "move"
destination = "~/Documents/Faturalar/{year}"
```

**Eski kurulum dosyaları çöp kutusuna**

```toml
[[rule]]
name = "Eski kurulum dosyaları"
sources = ["~/Downloads"]
kinds = ["installers"]
older_than = "30d"
action = "trash"
```

**Ekran görüntüleri her ay için ayrı klasöre, tarih ön ekiyle**

```toml
[[rule]]
name = "Ekran görüntüleri"
sources = ["~/Desktop"]
kinds = ["images"]
name_regex = "(?i)^(screenshot|screen shot|ekran görüntüsü)"
action = "move"
destination = "~/Pictures/Ekran Görüntüleri/{year}-{month}"
rename_to = "{date}_{name}.{ext}"
```

**"sakla" diye işaretlenen her şeyi koru** (bunu en başa koyun)

```toml
[[rule]]
name = "Saklananlar"
sources = ["~/Downloads", "~/Desktop"]
name_regex = "(?i)(keep|sakla)"
action = "skip"
```

**İndirilenler'de kalanları türüne göre yine İndirilenler'in içinde sırala**

```toml
[[rule]]
name = "Kalanları sırala"
sources = ["~/Downloads"]
older_than = "2w"
kinds = ["images", "documents", "archives", "audio", "video"]
action = "move"
destination = "Sirali/{kind}"     # göreli: ~/Downloads/Sirali/images, ...
```

**Kamera klasöründeki fotoğrafları yedekle, asılları yerinde kalsın**

```toml
[[rule]]
name = "Fotoğraf yedeği"
sources = ["D:/Kamera"]
recursive = true
kinds = ["images", "video"]
action = "copy"
destination = "E:/Yedek/Fotoğraflar/{year}/{month}"
on_conflict = "skip"
```

**İndirilenler'i tıkayan büyük dosyalar**

```toml
[[rule]]
name = "Büyük dosyalar"
sources = ["~/Downloads"]
size_min = "2GB"
action = "move"
destination = "~/Büyük dosyalar"
```

**Geçici dışa aktarımları kalıcı olarak sil** (yalnızca eminseniz)

```toml
[[rule]]
name = "Dışa aktarımları sil"
sources = ["~/Exports"]
name_glob = "export-*.csv"
older_than = "7d"
action = "delete"
allow_delete = true
```

## İzleme modu ve oturum açılışında başlatma

```sh
neatly watch               # Ctrl+C (ya da SIGTERM) o anki işi bitirip durdurur
neatly watch --settle 10   # yeni bir dosyaya dokunmadan önce 10 sn sessizlik bekle
```

`watch`, her kaynak klasör için işletim sisteminin dosya bildirimlerini (inotify,
FSEvents, ReadDirectoryChangesW) kullanır. Yeni ya da değişen bir dosya, `settle_seconds`
(varsayılan 3) boyunca değişmeden kaldığında işlenir; böylece hâlâ inmekte olan dosyalara
dokunulmaz, yarım indirme uzantıları zaten yok sayılır. `watch` başladığında zaten var
olan dosyalara dokunulmaz; onlar için bir kez `neatly run` çalıştırın. neatly'nin az önce
kendisinin oluşturduğu dosyalar kısa bir süre yok sayılır; böylece yeniden adlandırma
kuralları döngüye giremez.

neatly'nin arka planda çalışmaya devam etmesi için `neatly watch` komutunu oturum
açılışında başlatın.

### Windows

En kolayı: `Win+R` tuşlarına basın, `shell:startup` yazın ve orada hedefi şu olan bir
kısayol oluşturun:

```text
C:\Araclar\neatly.exe watch
```

Konsol penceresi olmadan çalıştırmak için Görev Zamanlayıcı'yı kullanın:

```powershell
$action  = New-ScheduledTaskAction -Execute "C:\Araclar\neatly.exe" -Argument "watch"
$trigger = New-ScheduledTaskTrigger -AtLogOn
Register-ScheduledTask -TaskName "neatly watch" -Action $action -Trigger $trigger `
  -Settings (New-ScheduledTaskSettingsSet -ExecutionTimeLimit 0) -Description "neatly ile klasörleri düzenle"
```

### macOS

`~/Library/LaunchAgents/org.neatly.watch.plist` dosyasını oluşturun (`neatly` yolunu
kendinize göre düzeltin):

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>org.neatly.watch</string>
  <key>ProgramArguments</key>
  <array>
    <string>/usr/local/bin/neatly</string>
    <string>watch</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardOutPath</key><string>/tmp/neatly-watch.log</string>
  <key>StandardErrorPath</key><string>/tmp/neatly-watch.log</string>
</dict>
</plist>
```

Ardından `launchctl load ~/Library/LaunchAgents/org.neatly.watch.plist` çalıştırın.
macOS ilk seferde neatly'ye İndirilenler, Masaüstü veya Belgeler klasörlerine erişim izni
vermenizi isteyebilir.

### Linux (systemd kullanıcı servisi)

`~/.config/systemd/user/neatly-watch.service` dosyasını oluşturun:

```ini
[Unit]
Description=neatly: tidy folders with rules

[Service]
ExecStart=%h/.local/bin/neatly watch --no-color
Restart=on-failure

[Install]
WantedBy=default.target
```

Ardından `systemctl --user enable --now neatly-watch.service` çalıştırın; kayıtları
`journalctl --user -u neatly-watch -f` ile izleyebilirsiniz.

## Komut satırı başvurusu

```text
neatly [SEÇENEKLER] <KOMUT>

Komutlar:
  init      Açıklamalı örnek bir ayar dosyası yazar (değiştirmek için --overwrite)
  validate  Ayar dosyasındaki hataları denetler
  plan      `run` komutunun ne yapacağını, hiçbir şeyi değiştirmeden gösterir (--json)
  run       Kuralları şimdi uygular (her değişiklik `undo` için günlüğe yazılır) (--json)
  undo      En son çalıştırmayı geri alır (--json)
  watch     Kaynak klasörleri izler ve gelen yeni dosyaları düzenler (--settle SANİYE)

Seçenekler:
  -c, --config <DOSYA>     Ayar dosyası [ortam: NEATLY_CONFIG]
      --journal-dir <KLS>  Geri alma günlüklerinin klasörü [ortam: NEATLY_JOURNAL_DIR]
      --force              Dosya sistemi kökünü ya da ev klasörünün kendisini kaynak olarak kabul et
      --no-color           Renkli çıktıyı kapat (NO_COLOR değişkeni de dikkate alınır)
```

**Çıkış kodları:** `0` başarılı ("yapılacak bir şey yok" / "geri alınacak bir şey yok"
dahil), `1` bazı işlemler başarısız oldu ya da çalışma sırasında bir hata oluştu, `2`
geçersiz ayar ya da hatalı kullanım.

`neatly plan --json`, betiklerde kullanışlı olması için planı JSON olarak yazdırır.

