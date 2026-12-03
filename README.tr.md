<p align="center">
  <img src="assets/banner.svg" alt="neatly: kural tabanlı dosya düzenleyici. Önce önizleme, her şey geri alınabilir, tek program." width="860">
</p>

<p align="center">
  Bir TOML dosyasına birkaç kural yazarsınız; neatly neyi nereye taşıyacağını gösterir,
  siz deyince yapar ve isterseniz her şeyi geri koyar.
</p>

<p align="center">
  <a href="https://github.com/hytztrk-ux/neatly/actions/workflows/ci.yml"><img src="https://github.com/hytztrk-ux/neatly/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/lisans-MIT-blue.svg" alt="Lisans: MIT"></a>
  <img src="https://img.shields.io/badge/rust-1.95%2B-orange.svg" alt="Rust 1.95+">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey.svg" alt="Platformlar: Linux, macOS, Windows">
</p>

<p align="center"><a href="README.md">English</a> · <b>Türkçe</b> · <a href="README.zh-CN.md">简体中文</a></p>

---

Dağınık bir İndirilenler klasörü, onun için hazırlanan plan ve henüz hiçbir şeye
dokunulmamış hâli:

<p align="center"><img src="assets/cli-plan.svg" alt="Örnek İndirilenler ve Masaüstü klasörleri için neatly plan çıktısı" width="780"></p>

`neatly run` bu planı uygular. Aynı iki klasörün önceki ve sonraki hâli:

<p align="center"><img src="assets/before-after.svg" alt="neatly run öncesi ve sonrası klasör ağacı" width="780"></p>

`.part` dosyası hâlâ inmekte olan bir indirmedir ve yok sayılır; `keep-passport-scan.pdf`
bir `skip` kuralıyla korunur; 41 günlük kurulum dosyası çöp kutusuna gider; `.deb`
dosyası yalnızca beş günlük olduğu için hiçbir kurala uymaz.

TOML düzenlemek istemeyenler için bir de masaüstü uygulaması var. Komut satırıyla aynı
kütüphaneyi kullanır:

<p align="center"><img src="assets/gui-preview-tr.png" alt="Bir planın önizlemesini gösteren neatly-gui (Türkçe arayüz)" width="860"></p>

Yukarıdaki her şey, sürüm derlemesi geçici bir ev klasörü üzerinde çalıştırılarak
yakalandı. Çalıştırma ve geri alma çıktısı aşağıda, [Geri alma](#geri-alma) bölümünde.
Komut satırı çıktısı şimdilik yalnızca İngilizcedir.

## Hızlı başlangıç

Linux, macOS ve Windows için hazır derlenmiş dosyalar [Releases sayfasında](https://github.com/hytztrk-ux/neatly/releases). Kaynaktan derlemek için Rust 1.95 veya üstü gerekir:

```sh
git clone https://github.com/hytztrk-ux/neatly
cd neatly
cargo build --release
# target/release/neatly ve target/release/neatly-gui
```

Yalnızca komut satırı aracı için:
`cargo install --git https://github.com/hytztrk-ux/neatly neatly-cli`.

Ardından:

```sh
neatly init        # açıklamalı örnek bir ayar dosyası yazar ve yerini söyler
neatly validate    # dosyayı denetler
neatly plan        # ne olacağını gösterir; hiçbir şeyi değiştirmez
neatly run         # uygular ve bir geri alma günlüğü yazar
neatly undo        # son çalıştırmada yapılan her şeyi geri koyar
```

Yukarıdaki görüntülerde kullanılan ayar dosyası, `neatly init` komutunun yazdığı örnektir.
Dosyayı düzenleyin, `neatly plan` komutunu yeniden çalıştırın ve plan istediğiniz gibi
olana kadar tekrarlayın.

| Sistem  | Ayar dosyası                                       | Geri alma günlükleri                            |
|---------|----------------------------------------------------|-------------------------------------------------|
| Linux   | `~/.config/neatly/neatly.toml`                     | `~/.local/share/neatly/journal/`                |
| macOS   | `~/Library/Application Support/neatly/neatly.toml` | `~/Library/Application Support/neatly/journal/` |
| Windows | `%APPDATA%\neatly\neatly.toml`                     | `%LOCALAPPDATA%\neatly\journal\`                |

Başka bir dosya için `--config DOSYA` seçeneğini ya da `NEATLY_CONFIG` ortam değişkenini
kullanın.

Linux'ta masaüstü uygulaması OpenGL destekli bir X11 ya da Wayland oturumu ister. Derleme
eksik sistem kütüphaneleri yüzünden durursa, Debian/Ubuntu'da:

```sh
sudo apt install libxkbcommon-dev libwayland-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
```

## Bir kural nasıl görünür

```toml
[[rule]]
name = "Invoices"
sources = ["~/Downloads"]
kinds = ["documents"]
name_regex = "(?i)(invoice|receipt|fatura|makbuz|dekont)"
action = "move"
destination = "~/Documents/Invoices/{year}"
```

Kurallar yukarıdan aşağıya denenir ve bir dosyaya uyan ilk kural kazanır. Bir kuralın
içindeki bütün filtrelerin uyması gerekir. Öğrenilecek şeyin çoğu bu kadar; bütün
anahtarların listesi [docs/reference.tr.md](docs/reference.tr.md) dosyasında.

## Neler yapar

- **Filtreler:** uzantı, tür (görsel, belge, arşiv, kurulum dosyası, ses, video), ad
  deseni (glob), ad için düzenli ifade, boyut ve değiştirilme ya da oluşturulma zamanına
  göre yaş.
- **Eylemler:** `move`, `copy`, `rename`, `trash`, `delete` (kuralda
  `allow_delete = true` ister) ve `skip`.
- **Şablonlar:** hedef klasör ve yeni ad için `{year}`, `{month}`, `{date}`, `{name}`,
  `{ext}`, `{kind}` ve birkaç tane daha. Göreli hedefler kaynak klasörün içinde kalır.
- **Ad çakışmalarında** varsayılan olarak numaralı bir ad kullanılır (`rapor (1).pdf`);
  kural bazında atlamayı ya da üzerine yazmayı seçebilirsiniz. Üzerine yazarken eski dosya
  önce çöp kutusuna gider.
- **`neatly watch`** yeni gelen dosyaları, değişmeleri durduktan sonra işler. Yarım
  indirmeler (`.part`, `.crdownload`, ...) yok sayılır.
- Betikler için `plan`, `run` ve `undo` komutlarında **`--json`**.
- Her arayüz **tek bir program**; arka plan servisi ya da veritabanı yok. Geri alma
  günlüğü, her çalıştırma için bir JSON-lines dosyasıdır.

Bu derlemede ölçülenler (Linux x86_64, release profili, strip edilmiş): `neatly` programı
3,8 MiB, `neatly-gui` 15 MiB. Yukarıdaki 13 dosyalık örnekte `neatly plan` ve `neatly run`
en fazla yaklaşık 11 MB bellek kullandı. Daha büyük klasörler daha fazlasını ister; onları
ölçmedik.

## Nasıl çalışır

```mermaid
flowchart LR
    A[neatly.toml] --> B[doğrulama]
    B --> C[plan<br/>diske yalnızca bakar]
    C -->|neatly plan / Önizle| D[planı göster]
    C -->|neatly run / Çalıştır| E[uygula]
    E --> F[(günlük<br/>run-*.jsonl)]
    F -->|neatly undo| G[dosyaları geri taşı,<br/>boş klasörleri sil]
    W[neatly watch] -->|durulmuş dosyalar| C
```

Planlama ve uygulama ayrı adımlardır. Plan, kurallardan ve klasörlerin o anki hâlinden
hesaplanan bir eylem listesidir. Uygulama sırasında her dosya ve hedef, işlemden hemen önce
yeniden denetlenir; her değişiklik gerçekleştiği anda günlüğe eklenir. Günlük
yazılamazsa çalıştırma durur.

Alışılmış seçenekle, yani `mv` çalıştıran bir betik ya da zamanlanmış görevle
karşılaştırma:

|                                         | neatly | betikte `mv` |
|-----------------------------------------|:------:|:------------:|
| Önce ne olacağını gösterir              |  evet  |  siz eklersiniz |
| Son çalıştırmayı geri alma              |  evet  |  hayır       |
| Ad çakışmaları                          |  numaralı ad, atla ya da çöpe atarak üzerine yaz | korumazsanız üzerine yazar |
| Hâlâ inen dosyaları yok sayar           |  evet  |  siz eklersiniz |
| Linux, macOS ve Windows'ta aynı ayar    |  evet  |  genellikle hayır |
| İstediğiniz her mantık                  |  hayır |  evet        |

## Güvenlik modeli

1. **Önce önizleme.** `neatly plan` ve uygulamadaki *Önizle* düğmesi diske yalnızca bakar.
2. **Yalnızca kaynakların içinde.** Bir dosya ancak kuralın kaynak klasörlerinden birinin
   içindeyse ve ayarlanan derinliği aşmıyorsa işlenir. Denetimden önce yollar kanonik hâle
   getirilir.
3. **Sembolik bağlantılarla dışarı kaçış yok.** Sembolik bağlantılar ne tarama sırasında
   ne de izleyicinin bildirdiği yollarda izlenir; her dosyanın gerçek klasörü denetlenir.
   Böylece bir bağlantı ya da junction ile kaynakların dışındaki dosyalara ulaşılamaz.
   Bağlantıların kendilerine de dokunulmaz.
4. **neatly'nin kendi dosyaları yasak bölge.** Ayar dosyası ve günlük klasöründeki her şey,
   bir kaynak klasörün içinde dursa bile asla işlenmez.
5. **Tehlikeli kaynaklar yok.** Dosya sisteminin kökü (`/`, `C:\`) ya da ev klasörünüzün
   kendisi, `--force` vermediğiniz sürece kaynak olarak reddedilir. `~` yerine
   `~/Downloads` klasörünü düzenleyin.
6. **Varsayılan olarak geri getirilebilir.** `trash` sistemin çöp kutusunu kullanır.
   `overwrite`, eski dosyayı yenisiyle değiştirmeden önce çöp kutusuna gönderir. `delete`
   için kuralda `allow_delete = true` ile onay vermek gerekir.
7. **Her şey günlüğe yazılır.** Her değişiklik gerçekleştiği anda günlüğe eklenir ve diske
   aktarılır.
8. **İşlemden önce yeniden denetim.** Bir dosyayı işlemeden hemen önce neatly, onun hâlâ
   normal bir dosya olduğunu ve hedefin hâlâ boş olduğunu yeniden denetler.

## Geri alma

Her `neatly run` ve `neatly watch` tarafından işlenen her dosya grubu bir günlük dosyası
(`run-<zaman>.jsonl`) yazar. `neatly undo`, henüz geri alınmamış en son günlüğü tersine
çevirir ve dosyanın adını `*.undone.jsonl` yapar. Komutu yeniden çalıştırmak bir önceki
çalıştırmayı geri alır.

<details>
<summary>Yukarıdaki örneğin çalıştırma ve geri alma çıktısı</summary>

<p align="center"><img src="assets/cli-run.svg" alt="neatly run çıktısı" width="780"></p>
<p align="center"><img src="assets/cli-undo.svg" alt="neatly undo çıktısı" width="780"></p>

</details>

- Taşınan ve yeniden adlandırılan dosyalar yerlerine döner. Eski yerde artık yeni bir
  dosya varsa ona dokunulmaz ve kayıt başarısız olarak bildirilir.
- Çalıştırmanın oluşturduğu kopyalar silinir.
- neatly'nin oluşturduğu klasörler boş kalmışsa silinir.
- **Çöp kutusuna gönderilen dosyalar geri alma ile geri gelmez.** Bunlar *neatly
  tarafından geri getirilemez* olarak bildirilir; onları çöp kutusundan geri yükleyin.
  Kalıcı olarak silinen dosyalar geri gelmez.

**`neatly undo` çalıştırmadan önce `neatly watch` komutunu durdurun.** Aksi hâlde izleyici,
geri getirilen dosyaları yeni gelmiş gibi görür ve yeniden düzenler.

## Masaüstü uygulaması

`neatly-gui`, [egui](https://github.com/emilk/egui) ile yazıldı. Varsayılan ayar dosyasını
ya da ilk argümanda veya `NEATLY_CONFIG` değişkeninde verilen dosyayı açar; hiçbiri yoksa
örneği yükler ve kaydetmeyi önerir. Kural ekleyip silebilir, sıralarını değiştirebilir,
her kuralı bir formda düzenleyebilir, önizleyebilir, onay verdikten sonra çalıştırabilir ve
son çalıştırmayı geri alabilirsiniz. Arayüz Türkçe ve İngilizcedir; `LANG` değişkeni `tr`
ile başlıyorsa Türkçe açılır.

Uygulama `watch` çalıştırmaz; bunun için komut satırını ya da bir oturum açılışı öğesini
kullanın ([nasıl](docs/reference.tr.md#i̇zleme-modu-ve-oturum-açılışında-başlatma)).

## Sınırlamalar

neatly 0.1'in yapmadıkları ya da iyi yapmadıkları:

- **Uygulamadan kaydedince TOML dosyasındaki yorumlar kaybolur.** Uygulama dosyayı okuduğu
  içerikten yeniden yazar. Önemsediğiniz yorumlar varsa bir kopyasını saklayın. Uygulama
  `[settings]` bölümünü de düzenlemez (olduğu gibi korur).
- **Taşımalar atomik değildir.** neatly, taşımadan hemen önce hedefin boş olduğunu
  denetler; ancak taşımanın kendisi atomik bir "üzerine yazmama" işlemi değildir. Başka bir
  program tam o anda aynı dosyayı oluşturursa onun yerine geçilebilir.
- **Oluşturulma zamanı** (`date_field = "created"`) her dosya sisteminde yoktur (bazı Linux
  dosya sistemleri, ağ paylaşımları). Olmadığı yerde `created` yaş filtreleri uymaz ve tarih
  yer tutucuları değiştirilme zamanını kullanır.
- **Türler uzantıya göre belirlenir**, dosya içeriğine bakılmaz.
- **İzleme modu** yalnızca başladıktan sonraki değişikliklere tepki verir. Bütün bir
  klasör, alt klasörleriyle izlenen bir klasöre taşındığında içindeki dosyalar bir sonraki
  `neatly run` çalıştırmasına kadar fark edilmeyebilir. Ağ sürücüleri çoğu zaman değişiklik
  bildirimi hiç göndermez.
- **Geri alma çalıştırma başınadır ve tek seferliktir**; başka programların sonradan yaptığı
  değişiklikleri geri almaz.
- **Geçerli UTF-8 olmayan dosya adları** bir uyarıyla atlanır.
- `%VAR%` açılımı her platformda uygulanır; bu yüzden bir yoldaki `%AD%` biçimindeki metin
  değişken olarak okunur.
- Komut satırı çıktısı yalnızca İngilizcedir; masaüstü uygulaması Türkçe ve İngilizcedir.

## Yol haritası

Kabaca öncelik sırasıyla:

- Uygulamadan kaydederken yorumları korumak.
- Uygulamada izleme modu ve sistem tepsisi simgesi.
- Eski çalıştırmaları seçmek için `undo --list` ve `undo <çalıştırma>`.
- Daha fazla filtre: içerik türü tespiti, fotoğraflar için EXIF tarihi, yol üzerinde glob,
  olumsuzlama.
- Daha fazla eylem: arşiv açma, komut çalıştırma.
- Kural başına zamanlama.
- winget, Homebrew, Flatpak ve Debian paketleri.

## Belgeler

- [docs/reference.tr.md](docs/reference.tr.md): bütün ayar anahtarları, eylemler, çakışma
  politikaları, şablonlar, türler, tarifler, `watch` komutunu her sistemde oturum
  açılışında başlatma ve çıkış kodlarıyla birlikte komut satırı başvurusu.
- [neatly.example.toml](neatly.example.toml): açıklamalı örnek ayar dosyası.
- [CHANGELOG.md](CHANGELOG.md) ve [CONTRIBUTING.md](CONTRIBUTING.md) (İngilizce; issue ve
  pull request'lerde Türkçe yazabilirsiniz).

## Lisans

MIT, bkz. [LICENSE](LICENSE).

---

<p align="center"><sub><a href="https://nexnexus.com">NEXNEXUS</a> bünyesinde geliştirilip sürdürülüyor.</sub></p>
