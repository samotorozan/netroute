<p align="center"><img src="ui/src-tauri/icons/128x128@2x.png" width="112" alt=""></p>
<h1 align="center">NetRoute</h1>
<p align="center">Seçtiğin oyun ve uygulamalar telefonunun mobil verisinden çıksın.<br>Geri kalan her şey ev internetinde kalsın.</p>
<p align="center">
  <a href="https://github.com/samotorozan/netroute/releases/latest"><b>Windows için indir</b></a> ·
  <a href="README.md">English</a>
</p>

![NetRoute penceresi: yan yana ev interneti ve mobil veri, altında uygulama listesi](docs/images/app-tr.png)

Ev internetini başkalarıyla paylaşıyorsan yan odadaki bir indirme oyundaki pingini
bozabilir. Telefonunu tak, oyunu **Mobil** yap; yalnızca o oyun mobil veri kullansın.
İndirmelerin ve tarayıcın ev internetinden devam eder.

## Özellikler

- **Uygulama başına tek düğme.** Pencereden ya da saatin yanındaki simgeden Ev veya Mobil seçersin. Yeniden başlatmak gerekmez.
- **Canlı değerler.** İki ağ için ping, jitter, paket kaybı ve hız.
- **Mobil veri sayacı.** Bugün ve bu ay ne kadar kullandığını gösterir.
- **CS2 ve Dota 2 için doğrudan rota.** Oyun paketleri sanal ağdan geçmeden telefondan çıkar.
- **Yedek.** Telefonu çekersen her şey ev internetine döner. Ethernet koparsa ev trafiği Wi-Fi'ye geçer.
- **Windows ile başlama.** Hizmet olarak çalışır, her seferinde izin sormaz.
- Türkçe ve İngilizce.

## Kurulum

64 bit Windows 10 veya 11 ve internetini USB ile paylaşabilen bir telefon gerekir.

1. [Sürümler](https://github.com/samotorozan/netroute/releases/latest) sayfasından `NetRoute_…_x64-setup.exe` dosyasını indirip çalıştır.
2. Kurulum dosyası kod imzalı değil. Bu yüzden Windows SmartScreen "Windows kişisel bilgisayarınızı korudu" uyarısı gösterebilir. Devam etmek için **Ek bilgi**, sonra **Yine de çalıştır** seçeneğine bas.
   Önce dosyayı doğrulamak istersen SHA-256 değerini sürüm sayfasındaki `SHA256SUMS.txt` ile karşılaştır:
   ```powershell
   Get-FileHash .\NetRoute_*_x64-setup.exe
   ```

## Kullanım

1. Telefonu USB ile bağla ve paylaşımı aç: iPhone'da **Kişisel Erişim Noktası**, Android'de **USB üzerinden internet paylaşımı**.
   iPhone için Apple'ın USB sürücüsü de gerekir; iTunes veya Apple Aygıtları uygulamasıyla gelir.
2. NetRoute'u açıp **Başlat** düğmesine bas. NetRoute sanal bir ağ bağdaştırıcısı eklediği için Windows yönetici izni ister.
3. Uygulamayı **Mobil** yap. Listede olmayan açık programlar için **Uygulama ekle** düğmesini kullan.

Ağ değişince uygulama yeniden bağlanır. Bu yüzden geçişi maç sırasında değil, maç arasında yap.
Pencereyi kapatınca NetRoute saatin yanında çalışmaya devam eder. Tamamen kapatmak için oradan **Çık** seçeneğine bas.

> Mobil veri kullanımı telefon paketinden düşer. Oyunlar az veri harcar, ama güncelleme ve indirmeler çok harcayabilir.

## Hile koruması

NetRoute bir VPN uygulaması gibi çalışır; oyunun sürecine, belleğine veya dosyalarına dokunmaz.
Riot Vanguard (VALORANT, League of Legends) ve FACEIT ile **denenmedi**.
Bir oyun açılmazsa NetRoute'u durdur ve lütfen [sorun bildir](https://github.com/samotorozan/netroute/issues).

## Sorun giderme

| Sorun | Çözüm |
|---|---|
| "Telefon bağlı değil" | Paylaşımı kapatıp aç, telefonun kilidini aç ve "Bu bilgisayara güven" sorusunu onayla. |
| Çökmeden sonra internet yok | NetRoute'u başlatıp durdur ya da bilgisayarı yeniden başlat. NetRoute'un rotaları yeniden başlatınca silinir. |
| Uygulama eski ağda kalıyor | Uygulamayı kapatıp yeniden aç. |
| Uygulama mobilde bağlanmıyor, evde çalışıyor | Operatörün engelliyor olabilir (örneğin bazı ülkelerde operatörler Discord'u engelliyor). Uygulamayı eve al. |
| Başka bir VPN açık | Yönlendirmeyi devralan iki program çakışabilir. VPN'i kapatıp yeniden dene. |

Günlük dosyası: `%ProgramData%\NetRoute\private\sing-box.log` (yalnızca yöneticiler okuyabilir).

## Gizlilik

NetRoute'ta hesap, kullanım takibi veya sunucu yok. Çalışırken iki ağı ölçmek için
`1.1.1.1` adresine ping atar, DNS için `1.1.1.1` kullanır ve haftada bir
`api.steampowered.com` adresinden Valve'ın herkese açık sunucu listesini indirir.
Ayarların bilgisayarında kalır.

## Nasıl çalışır?

NetRoute, [sing-box](https://github.com/SagerNet/sing-box) programını sanal bir ağ
bağdaştırıcısıyla çalıştırır ve trafiği program adına göre ayırır. Rust ile yazılmış
küçük bir motor yapılandırmayı hazırlar, takılıp çıkan ağları izler ve pencereyle
yerel bir kanaldan konuşur. Ayrıntılar: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (İngilizce).

## Kaynaktan derleme

Rust (MSVC araçlarıyla) ve Node.js 24 gerekir.

```powershell
scripts/build-installer.ps1            # kurulum dosyası: target/release/bundle/nsis
scripts/fetch-singbox.ps1; cargo test  # motor testleri (önce boş bir ui/dist klasörü oluştur)
cd ui; npm ci; npm test; npm run dev   # arayüz, tarayıcıda ve örnek verilerle
```

## Lisans

[MIT](LICENSE). Kurulum dosyası, GPL-3.0 veya sonrası lisanslı sing-box'ı da içerir;
ayrıntılar [THIRD_PARTY.md](THIRD_PARTY.md) dosyasında. NetRoute'un sing-box, Valve,
Riot Games, FACEIT veya Discord ile bağlantısı yoktur.
