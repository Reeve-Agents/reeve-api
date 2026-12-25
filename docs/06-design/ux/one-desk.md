# Screens for one person with one whole business

Status: proposed. Design targets F-UX-10, F-UX-11 and the screens of F-DP-14 to F-DP-22. No screen here exists. Each decision keeps the format of [the owner experience](experience.md); colours and spacing are those of the [daily view](daily-view-style.md).

## Rules for these screens

1. **Three things on top, never more.** The rest is a number that can be pressed.
2. **Every figure can be pressed** and says where it comes from.
3. **Never Rp0 for "we do not know".** The word is "belum tahu" / "not known".
4. **Reeve never says "terkirim" / "sent" or "sudah dibayar" / "paid" without the owner's word.**
5. **"Setelah" / "after", not "karena" / "because of".**
6. **No technical word:** not API, webhook, sync, token, experiment, hypothesis, SKU, margin.
7. **Money that Reeve does not move says so** on the same screen.
8. Both languages carry the same meaning; the Indonesian text is written first, because these owners read it.

| We mean | Indonesian on the screen | English on the screen |
|---|---|---|
| Promise of money | Belum masuk | Not in yet |
| Provisional | Sementara | Provisional |
| Sure | Pasti | Sure |
| Before ads | Sebelum iklan | Before ads |
| Trial | Coba dulu | Try it first |
| Limit for success | Dianggap berhasil kalau | It worked if |
| Go back | Kembalikan | Go back |
| Not enough data | Belum cukup data | Not enough data |
| Place | Tempat | Place |
| Card of a place | Yang boleh Reeve lakukan di sini | What Reeve may do here |
| Reserve | Sudah dipesan | Set aside |
| By hand | Kirim sendiri | You send it |

## The desk (F-UX-10)

```text
Meja hari ini                                [Jeda semua]
Terakhir dicek 09.40

1  Uang yang belum masuk
   3 orang, Rp2.350.000. Paling lama: 12 hari
   [Lihat teksnya]  [Nanti]

2  Hari ini terakhir
   Trip Dieng: 7 dari 10 kursi. Jadi berangkat?
   [Lihat hitungannya]

3  Coba dulu
   Minta DP 30% sampai 14 Januari
   [Lihat alasannya]

4 hal lain bisa menunggu

Setelah kamu kirim teks: Rp1.350.000 masuk dalam 14 hari
Yang lain sudah dicek dan baik-baik saja
[Belum masuk] [Untung] [Coba dulu] [Tempat] [Kegiatan]
```

Order: money that is not in yet, "sudah dikirim?", what ends today with the earliest first, what ends later, what may be wrong, a proposal. Things of one kind are one line ("2 teks: sudah dikirim?"), so money and "sudah dikirim?" take one place each, and what ends today always has one.

| State | What it says |
|---|---|
| More than one ends today | The earliest is shown. Under the three: "2 lagi berakhir hari ini", or "3 hal lain, 2 berakhir hari ini". "Bisa menunggu" only when nothing behind it ends today |
| A text was opened and not answered | "2 teks: sudah dikirim?" for three days. Then it is off the desk and "belum tahu terkirim atau belum" on the list |
| Nothing to decide | "Tidak ada yang perlu kamu putuskan. Dicek 09.40." |
| Computer was off | First line: "Belum dicek sejak Selasa. Sedang dicek." |
| One part cannot be read | "Toko webmu belum bisa dibaca sejak 08.10. Yang lain ada di bawah." |
| Locked | Name of the business and how many things wait, nothing else (KEP-34) |
| Paused | "Semua dijeda. Tidak ada yang keluar, tempat tidak dibaca." |

## Money that is not in yet (F-DP-14)

```text
Belum masuk                                  [Tambah] [Tempel banyak]
Rina     foto nikah    Rp1.500.000   telat 12 hari
Budi     kursi trip    Rp350.000     janji Jumat
Kopi Tiga (merek)      Rp500.000     telat 3 hari

Ada yang sudah masuk?   [Rina] [Kopi Tiga] [Belum ada]
```

After the answer, one text at a time:

```text
Untuk Rina                                    Kirim sendiri
"Halo Kak Rina, ini Sari dari Sari Foto. Sisa foto nikah
Rp1.500.000 jatuh tempo tanggal 13. Kalau sudah ditransfer,
kabari ya kak. Terima kasih."
[Buka WhatsApp]  [Ubah]  [Jangan Rina]

Sudah kamu kirim?   [Sudah]  [Tidak jadi]  [Nanti]
```

| State | What it says |
|---|---|
| No answer to "has it come in?" | "Reeve belum menyiapkan teks, karena belum tahu siapa yang sudah bayar." |
| Opened, no answer | "Belum tahu terkirim atau belum." A second press: "Mungkin sudah terkirim. Buka lagi?" |
| Part came | "Masuk Rp500.000. Sisa Rp1.000.000." with ten minutes to take it back |
| Disputed | "Rina bilang sudah bayar. Reeve tidak menagih sampai kamu putuskan." |
| Held by the check | The reason in one line, for example "Angkanya beda dengan daftar" |
| Empty | "Tidak ada yang belum masuk." and nothing more |

## What really earns (F-DP-15)

```text
Untung bulan November                         Sebelum iklan
                      Terjual   Tersisa per buah
Kue Lapis               103        Rp9.400    Pasti
Nastar                   61       -Rp1.200    Pasti
Kotak rapat               9        belum tahu Modal belum diisi

Kamu pasang iklan bulan November?  [Isi angkanya] [Tidak pasang] [Belum tahu]
Cocok dengan uang cair: ya, selisih Rp0
[Dari mana angka ini?]
```

A minus is written with the word: "rugi Rp1.200", not only with a sign or a colour. While "Sebelum iklan" stands there, no button says keep, raise or stop.

## Try it first (F-DP-16)

```text
Coba dulu: minta DP 30%
Kenapa: di 6 dari 7 trip, kursi dengan DP lebih cepat penuh
Dianggap berhasil kalau: kursi penuh 3 hari lebih cepat
Dicek tanggal: 14 Januari
Kalau tidak berhasil: kembali ke DP 20%, satu tekanan
Biaya: Rp0
[Coba]  [Jangan sekarang]  [Jangan pernah yang begini]  [Jelaskan dulu]
```

While it runs: "Jalan sampai 14 Januari. Hasilnya belum ditampilkan, karena angka di tengah jalan sering menipu." On the day one of three: keep, go back, "Belum cukup data. Reeve tidak menyimpulkan apa-apa."

## Places (F-UX-11)

```text
Tempat                                        [Tambah]
Shopee              dari berkas   sampai 30 Nov     Rp0
Toko web            dibaca        09.12             Rp0
WhatsApp            kirim sendiri                   Rp0
TikTok Shop         belum disambung  [Bisa?]
```

A press opens the card in five lines: what Reeve reads, what it may change ("tidak ada" at the start), until when the permission lasts, what it costs, what stays when it is gone. Then "Lepas tempat ini". For a place that cannot be connected the first line is the reason and the second the way by file or by hand.

## A trip, a brand, a job

| Screen | Top line | What the owner can press |
|---|---|---|
| Trip (F-DP-18) | "Dieng, 7 dari 10 kursi, putuskan 12 Januari" | Seats, papers ("sudah lihat"), three figures: go, move, cancel |
| Brand (F-DP-19) | "Kopi Tiga: 1 dari 2 video selesai, dibayar 10 hari sesudah selesai" | Promises, versions, "koreksi ke-3, disepakati 2" |
| Job (F-DP-17) | "Dewi, 10 foto, Rp75.000, Jumat. Sudah dipesan dari anggaran" | Text, "sudah setuju?", proof, "selesai", "sudah kamu bayar?" |
| Call (F-CN-25) | "Telepon Rina: dua teks belum dijawab" | Two sentences to say, number, what came of it |
| One fact, all places (F-DP-22) | "Kue Lapis Rp85.000. Tiga tempat masih Rp80.000" | Each place by name; steps by hand where Reeve only reads |
| Content (F-DP-19) | "Versi 2 dari teks videomu, 40 kata lebih pendek" | Versions beside each other, take one, go back |
| Page health (F-DP-21) | "Link pesan di toko webmu tidak jalan" | Repair, steps by hand, later |

## Small window, big text, no mouse

- The desk is one column. At 390 px and with text at double size every button is still reachable without moving sideways.
- State is a word, never only a colour: "telat 12 hari", "rugi", "belum tahu".
- Order for the keyboard is the order on the screen. After a press the focus goes to the result line.
- A list of more than 20 lines loads in parts and says how many there are.

## Before a screen is accepted

One test with somebody who does not know Reeve: show the desk for ten seconds and ask "who should you write to, and what happens if you do nothing?". Two right answers from three people, or the screen is changed.
