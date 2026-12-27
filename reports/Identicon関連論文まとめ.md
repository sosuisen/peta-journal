# Identiconは実装が先行し、論文が後から追う

Identiconそのものを提案・主題とする査読論文は、今回の調査範囲では確認できなかった。Identiconは Don Park が2007年1月18日にブログで公開した実装が起源であり、学術上の先行概念は Perrig & Song (1999) の「ハッシュ可視化」と Lewis et al. (2004) の「VisualIDs」である ([Wikipedia: Identicon](https://en.wikipedia.org/wiki/Identicon); [Wikipedia: Distinguishable interfaces](https://en.wikipedia.org/wiki/Distinguishable_interfaces))。したがって文献リストの中核は、Identicon自体ではなく、その周囲にある四つの研究群になる。すなわち、ハッシュ可視化の基礎と新方式の提案、鍵フィンガープリント比較のユーザビリティ・セキュリティ評価、ファイルアイコンやアンチフィッシングへの応用、そして認証セレモニーやブロックチェーンのアドレス検証である。評価研究の結論は一貫していて、画像表現は速く直感的だが方式ごとの成績差が大きい ([Tan et al. 2017](https://dl.acm.org/doi/10.1145/3025453.3025733))。一方、Park型のブロック図形、GitHub Identicon、Blockies、Jazzicon を直接評価した査読付きユーザ研究は見つからず、ここが明確な研究上の空白である。本レポートは約60件の文献を、査読論文、学位論文・プレプリント・技報、ブログ・ソフトウェアに区分して示す。**重要な制約として、元の調査では論文本文をほぼ取得できず、書誌と要旨の大半は検索結果のスニペットによる確認である。** Google Scholar、ACM DL、J-STAGE、CiNii などのサイト内検索も実行できていないため、網羅性は保証できない。**追記(2026-12-27):** その後、別環境から原典ページと Crossref を開いて一部の項目を照合した。照合できた項目は検証欄に「原典照合済」と記した。

## 表の読み方と検証状況の基準

各表の「区分」は、査読付きの会議・ジャーナル論文を「査読」、学位論文を「学位」、arXiv等のプレプリントを「プレプリント」、自己公開文書を「技報」、それ以外を「ブログ」「ソフトウェア」「発表」と記す。「検証」欄の「確認済」は、題名・著者・年・掲載先が検索結果上で一致して確認できたことを意味し、本文を読んで確かめたという意味ではない。「一部未確認」は、欄内に示した項目が元ノートで裏付けられていないことを示す。要旨中の数値は、ノートに出典URL付きで記録されていたものだけを載せた。題名は原語のままである。

## 起源は2007年のブログで、査読論文ではない

Identiconは、ブログのコメント投稿者のIPアドレスから派生値を作り、9ブロックの画像として名前の横に表示する機能として登場した ([Wikipedia: Identicon](https://en.wikipedia.org/wiki/Identicon))。同じ2007年のうちに MonsterID、Wavatars、WP-Identicon が続き、その後も Vash、RoboHash、GitHub Identicon、Blockies、Jazzicon、LifeHash と派生が続いたが、いずれもソフトウェアかブログ記事である ([awesome-identicons](https://github.com/drhus/awesome-identicons))。GitHub は2013年8月に、Gravatar未設定ユーザ向けの5×5ピクセルのIdenticon自動生成を始めた ([GitHub Blog](https://github.blog/news-insights/company-news/identicons/))。

さらに古い系譜として、1996年ごろに Hal Finney がメーリングリストで「visual hash」を提起し、Raph Levien が PGP Snowflake として実装した経緯がある ([levien.com](https://levien.com/snowflake-explain.html))。これも論文ではない。Park の記事は、動的IPでは画像が変わる問題に触れ、SHA1(CIDR(IP) + salt) に変える案も挙げている。名前の第一候補は identicon だったが他で使われていたため identiglyph も検討した、という追記もある。各ブロックの形、回転、色の決め方はこの記事には書かれていない。つまりIdenticonを引用する場合、一次資料は Park のブログとリポジトリであり、学術的根拠としては次節の Perrig & Song (1999) を併記するのが妥当である。

| 作者(年) | 題名・名称 | 区分 | URL | 概要 | 検証 |
|---|---|---|---|---|---|
| Don Park (2007-01-18) | Visual Security: 9-block IP Identification | ブログ | [原URL](http://www.docuverse.com/blog/donpark/2007/01/18/visual-security-9-block-ip-identification)、[Web Archive](https://web.archive.org/web/20080703155519/http://www.docuverse.com/blog/donpark/2007/01/18/visual-security-9-block-ip-identification)、[冒頭の転載](https://scrapbox.io/lookdev/Identicon) | ブログ「Don Park's Daily Habit」の2007/01/18付記事。投稿者のIPアドレスから SHA1(IP + salt) の先頭4バイトを取り、その32ビット値から9ブロックの画像を作って名前の横に表示する。Identiconの起源 | 原典照合済(Web Archive のスナップショットで題名、日時、本文を確認) |
| Don Park (2007) | Identicon(原実装) | ソフトウェア | [github.com/donpark/identicon](https://github.com/donpark/identicon) | 原実装のソースコード | 確認済(一覧サイト経由) |
| Phil Haack (2007-01-22) | Identicons as Visual Fingerprints | ブログ | [haacked.com](https://haacked.com/archive/2007/01/22/Identicons_as_Visual_Fingerprints.aspx) | 実IPを明かさず投稿者を識別する手段として紹介した最初期の反応 | 確認済 |
| Andreas Gohr (2007) | MonsterID | ソフトウェア | [GitHub](https://github.com/splitbrain/monsterID)、[記事](https://www.splitbrain.org/blog/2007-01/20_monsterid_as_gravatar_fallback) | モンスター画像型の派生 | 確認済 |
| Shamus Young (2007) | Wavatars | ブログ | [shamusyoung.com](http://www.shamusyoung.com/twentysidedtale/?p=1462) | 顔型の派生 | 確認済(一覧サイト経由) |
| Scott Sherrill-Mix (2007) | WP-Identicon | ブログ・ソフトウェア | [sherrillmix.com](http://scott.sherrillmix.com/blog/blogger/wp_identicon/) | WordPress向け実装 | 確認済(一覧サイト経由) |
| Raph Levien (1996) | PGP Snowflake / Snowflakes explained | ブログ・ソフトウェア | [levien.com](https://levien.com/snowflake-explain.html) | Finney の visual hash の着想を雪片の手続き生成として実装 | 一部未確認(一覧サイトでは掲載年が2018で、解説ページの年とみられる) |
| Alexander von Gernler (2008) | OpenSSH randomart (Visual Host Key) | ソフトウェア | [rootshell.be](https://blog.rootshell.be/2008/07/15/ssh-fingerprint-ascii-visualization/) | OpenSSH 5.1で導入されたASCIIアート表示。Perrig & Song を基にする | 確認済 |
| Terrence Cole (2011) | Vash | ソフトウェア | [GitHub](https://github.com/thevash/vash) | 抽象画像型のビジュアルハッシュ。後に Tan et al. が評価対象とした | 確認済(一覧サイト経由) |
| Colin Davis (2011) | RoboHash | ソフトウェア | [GitHub](https://github.com/e1ven/Robohash) | ロボット画像型 | 確認済(一覧サイト経由) |
| Jason Long / GitHub (2013) | GitHub Identicon | ソフトウェア・ブログ | [GitHub Blog](https://github.blog/news-insights/company-news/identicons/)、[identicon.net](http://identicon.net/) | 5×5ピクセルの対称図形。正確なアルゴリズムは非公開と指摘されている | 確認済 |
| Daniel Mester Pirttijärvi (2014) | jdenticon | ソフトウェア | [GitHub](https://github.com/dmester/jdenticon) | JavaScript実装 | 確認済(一覧サイト経由) |
| Alex Van de Sande (2014) | Blockies | ソフトウェア | [GitHub](https://github.com/ethereum/blockies) | Ethereumアドレス用のブロック画像 | 確認済(一覧サイト経由) |
| Dan Finlay (2016) | Jazzicon | ソフトウェア | [GitHub](https://github.com/danfinlay/jazzicon) | MetaMaskのアドレス用アイコン | 確認済(一覧サイト経由) |
| David Roundy (文書は2016-12-14付) | visual-hash | ソフトウェア | [readthedocs](https://visual-hash.readthedocs.io/en/latest/) | Fractal、Flag、T-Flag、RandomArt、Identicon の各スタイルを実装 | 確認済 |
| Wolf McNally / Blockchain Commons (2018) | LifeHash | ソフトウェア・仕様 | [GitHub](https://github.com/BlockchainCommons/bc-lifehash)、[解説](https://developer.blockchaincommons.com/lifehash/) | SHA-256ダイジェストを16×16の種としてライフゲームを走らせる | 確認済 |
| Jussi Judin (2018-02) | Avatars, identicons, and hash visualization | ブログ | [barro.github.io](https://barro.github.io/2018/02/avatars-identicons-and-hash-visualization/) | Identicon系、アバター系、randomart を横断整理 | 一部未確認(本文未取得) |
| Austin Griffith (2018) | Vanity blockie miner for Ethereum | ブログ | [Medium](https://medium.com/@austin_48503/vanity-blockie-miner-for-ethereum-902fccf0a427) | 総当たりで目標に似た Blockies を生成できることを実証 | 確認済 |
| Urbit (2020) | Creating Sigils | ブログ | [urbit.org](https://urbit.org/blog/creating-sigils) | Urbit IDの記号生成 | 確認済(一覧サイト経由) |
| François Best (2021) | Hashvatars | ブログ | [francoisbest.com](https://francoisbest.com/posts/2021/hashvatars) | ハッシュ由来アバターの設計記事 | 確認済(一覧サイト経由) |
| drhus(継続更新) | awesome-identicons | 一覧サイト | [GitHub](https://github.com/drhus/awesome-identicons) | 上記のほか Stitchies、FlatHash、IdentiHeart、Hexicon、Polkadot-Identicon、Solacon などを収録 | 確認済 |

Gravatar の「Retro」も同一覧に載るが、年は一覧自体が「2010?」と疑問符を付けている。Unicornify と、Andrej Bauer の Random Art については、元ノートで一次資料を確認できていない。

## ハッシュ可視化は1999年に命名され、区別可能ビット数の拡大へ進んだ

学術的な出発点は Perrig & Song (1999) である。人間は無意味な文字列の比較が遅く不正確だという問題に対し、文字列を構造化画像に置き換える手法を提案し、ルート鍵検証とユーザ認証に適用した ([CMU project page](https://users.ece.cmu.edu/~adrian/projects/validation/index.html))。Dhamija がこれを認証に展開し、Déjà Vu の実験では**参加者の90%が画像で認証に成功し、パスワード・PINは約70%**だった ([USENIX](https://www.usenix.org/legacy/events/sec00/dhamija.html))。この結果は、抽象的な生成画像を人が再認できることを示す最も強い実証的根拠である。

その後の提案は、人が確実に区別できるビット数を実験で測り、引き上げる方向に進んだ。T-Flag は24ビット、CLPS/SCoP は60ビット、GANを用いる CEAL は123ビットを符号化する ([Hsiao et al. 2009](https://www.csie.ntu.edu.tw/~hchsiao/pub/2009_acsac.pdf); [Olembo et al. 2013](https://huelsing.net/wordpress/wp-content/uploads/2013/05/haisa-visualhash.pdf); [Azimpourkivi et al. 2020](https://www.usenix.org/conference/usenixsecurity20/presentation/azimpourkivi))。Web発の方式が審美性と実装の容易さを優先し、区別可能性の検証をほぼ欠くのとは対照的である。深層生成モデルを使う査読論文は CEAL だけが確認でき、後続は見つからなかった。

| 著者(年) | 題名 | 区分・掲載先 | DOI/URL | 要旨 | 検証 |
|---|---|---|---|---|---|
| Adrian Perrig, Dawn Song (1999) | Hash Visualization: a New Technique to improve Real-World Security | 査読。International Workshop on Cryptographic Techniques and E-Commerce (CrypTEC '99), pp. 131–138 | DOIなし。[PDF](https://users.ece.cmu.edu/~adrian/projects/validation/validation.pdf)、[書誌](https://passwordresearch.com/papers/paper30.html) | 無意味な文字列を構造化画像に置き換えるハッシュ可視化を提案。プロトタイプは Random Art | 一部未確認(掲載先・開始ページ・年は書誌サイトと Crossref の参考文献メタデータで一致。著者ページの原典は未取得) |
| Rachna Dhamija (2000) | Hash visualization in user authentication | 査読(短報)。CHI '00 Extended Abstracts, pp. 279–280 | [10.1145/633292.633455](https://dl.acm.org/doi/10.1145/633292.633455) | テキストパスワードの代わりにビジュアルハッシュを認証に使う提案 | 確認済 |
| Rachna Dhamija, Adrian Perrig (2000) | Déjà Vu: A User Study Using Images for Authentication | 査読。9th USENIX Security Symposium, pp. 45–58 | DOIなし。[USENIX](https://www.usenix.org/legacy/events/sec00/dhamija.html)、[PDF](https://static.usenix.org/events/sec2000/full_papers/dhamija/dhamija.pdf) | 既に見た Random Art 画像の再認による認証。成功率は画像90%、パスワード・PIN約70% | 確認済 |
| Carl M. Ellison, Steve Dohrmann (2003) | Public-key support for group collaboration | 査読。ACM Transactions on Information and System Security 6(4), pp. 547–565 | [10.1145/950191.950195](https://dblp.org/rec/journals/tissec/EllisonD03.html) | グループ生成の人間・機械プロセスを論じる。後続研究で「Flag」ビジュアルハッシュの出典とされる | 一部未確認(論文内での Flag の記述は本文未確認で、帰属は二次文献による) |
| Yue-Hsun Lin, Ahren Studer, Hsu-Chun Hsiao, Jonathan M. McCune, King-Hang Wang, Maxwell N. Krohn, Phen-Lan Lin, Adrian Perrig, Hung-Min Sun, Bo-Yin Yang (2009) | SPATE: small-group PKI-less authenticated trust establishment | 査読。MobiSys 2009, pp. 1–14。拡張版は IEEE Transactions on Mobile Computing 9, pp. 1666–1681 (2010) | [10.1145/1555816.1555818](https://api.crossref.org/works/10.1145%2F1555816.1555818)、[TMC版PDF](https://www.csie.ntu.edu.tw/~hchsiao/pub/2010_IEEE_TMC.pdf) | 小グループの信頼確立プロトコル。最後に各端末がビジュアルハッシュを表示して照合する | 原典照合済(Hsiao et al. 2009 が T-Flag の出典として本論文を引用。TMC版3.1節は T-Flags を新方式として提案し、8個の矩形×3ビットで24ビットと説明。MobiSys版の本文は未取得) |
| Hsu-Chun Hsiao, Yue-Hsun Lin, Ahren Studer, Cassandra Studer, King-Hang Wang, Hiroaki Kikuchi, Adrian Perrig, Hung-Min Sun, Bo-Yin Yang (2009) | A Study of User-Friendly Hash Comparison Schemes | 査読。ACSAC 2009, pp. 105–114 | 10.1109/ACSAC.2009.20、[著者PDF](https://www.csie.ntu.edu.tw/~hchsiao/pub/2009_acsac.pdf) | 400人超のオンライン実験でテキスト系と画像系のハッシュ比較方式を評価し、Flag Extension などを提案。方式別の正答率は次節の表を参照 | 原典照合済(著者9名とページを著者PDFと Crossref で確認) |
| Michael Oehler, Dhananjay Phatak, John Krautheim (2010) | Visualizing Your Key for Secure Phone Calls and Language Independence | 査読。VizSec 2010, pp. 64–69 | [PDF](https://userpages.cs.umbc.edu/phatak/publications/VizSec2010.pdf) | 通話鍵を幾何図形の配置で表示して照合する SASSY を提案 | 一部未確認(DOI) |
| Maina M. Olembo, Timo Kilian, Simon Stockhardt, Andreas Hülsing, Melanie Volkamer (2013) | Developing and Testing a Visual Hash Scheme | 査読。European Information Security Multi-Conference (EISMC 2013), pp. 91–100 | [書誌](https://www.athene-center.de/forschung/publikationen/developing-and-testing-a-visual-hash-scheme-1818)、[PDF](https://huelsing.net/wordpress/wp-content/uploads/2013/05/haisa-visualhash.pdf) | 既存方式は30ビット超を区別させられないとし、色・模様・形で60ビットを符号化する CLPS を設計 | 確認済(著者表記に出典間の揺れあり) |
| 同上 (2014) | Developing and testing SCoP – a visual hash scheme | 査読(ジャーナル)。Information Management & Computer Security 22(4), pp. 382–392 | [10.1108/IMCS-11-2013-0082](https://www.emerald.com/insight/content/doi/10.1108/IMCS-11-2013-0082/full/html) | 上記の拡張版。上下に並べた2画像の比較で平均正答率97%。電子投票の検証用途では限界 | 確認済 |
| Oleg Lobachev (2018、オンライン2017) | Direct Visualization of Cryptographic Keys for Enhanced Security | 査読(ジャーナル)。The Visual Computer 34, pp. 1749–1759 | 10.1007/s00371-017-1466-6、[Zenodo](https://zenodo.org/records/817656) | ハッシュではなく鍵のバイナリ列自体を直接可視化し、すり替えを目視で検出する | 確認済 |
| Julian Fietkau, Mandy Balthasar (2019) | Using hash visualization for real-time user-governed password validation | 査読(ワークショップ)。Mensch und Computer 2019 – Workshopband | [10.18420/muc2019-ws-302-04](https://dl.gi.de/handle/20.500.12116/25105)、[実装](https://github.com/jfietkau/Mosaic-Visual-Hash) | ステンドグラス風の MosaicVisualHash を設計し、パスワード入力の自己検証に応用 | 確認済 |
| Mozhgan Azimpourkivi, Umut Topkara, Bogdan Carbunar (2020) | Human Distinguishable Visual Key Fingerprints | 査読。29th USENIX Security Symposium, pp. 2237–2254 | [USENIX](https://www.usenix.org/conference/usenixsecurity20/presentation/azimpourkivi)、[PDF](https://www.cs.fiu.edu/~carbunar/ceal.pdf) | 生成ネットワークで風景画像に123ビットを符号化する CEAL。931人が3,996組をラベル付けし、最良のプリイメージ攻撃の成功率は最大0.0002% | 一部未確認(DOI。ページは一方の調査でのみ確認) |
| Dirk Loss, Tobias Limmer, Alexander von Gernler (2009-09-20) | The drunken bishop: An analysis of the OpenSSH fingerprint visualization algorithm | 技報(掲載先の記載なし) | [PDF](http://dirk-loss.de/sshvis/drunken_bishop.pdf) | 17×9=153マスの盤面を、MD5の128ビットを2ビット×64歩に分けてビショップが動く。被覆率は最大約42.48%、最小約1.31%。歩行の一部を逆順にすると、同じ絵になる別のフィンガープリントを多数作れる。衝突確率の具体値は示していない | 原典照合済(表紙の日付と数値を本文で確認。査読の有無は本文に記載なし) |
| Michael Luggen (2012) | Moji — The advent of large identifiers and how to conquer them as human | 学位(MSc Thesis) | [PDF](https://exascale.info/assets/pdf/students/MSc_Thesis_-_Michael_Luggen__14_09_2012.pdf) | 大きな識別子を人が扱う方法を主題とする | 一部未確認(大学名と内容要約) |
| Josh Montegna (2015) | 題名未確認(ビジュアルハッシュの実効エントロピーに関する学位論文。指導は David Roundy) | 学位 | [コピー](https://nanopdf.com/download/5b17e3a6a5589_pdf) | フラクタル型の実効エントロピーを129.5ビット、16進表記を91.5ビットと報告 | 一部未確認(正確な題名、学位種別、大学) |

## 比較実験は「画像は速いが方式次第」と結論し、関心は認証セレモニーへ移った

テキストと画像を直接比べた研究は、Hsiao et al. (2009)、Olembo et al. (2013/2014)、Tan et al. (2017) の三系統に集約される。Tan et al. は661人の実験で、**攻撃の成功率が最良の構成で6%、最悪で72%**に開くことを示し、候補から一致を選ぶ compare-and-select 方式を強く非推奨とした ([ACM DL](https://dl.acm.org/doi/10.1145/3025453.3025733))。テキスト側の基準は Dechand et al. (2016) で、1,047人の実験から、16進表記は部分プリイメージ攻撃に弱く、文ベースの符号化が最良だと結論した ([USENIX](https://www.usenix.org/conference/usenixsecurity16/technical-sessions/presentation/dechand))。Turner らの先行研究整理は英数字・数字表現のほうが概して良いと述べており、Tan らの「画像は速く直感的」と読み方が食い違う。ただし Tan ら自身が方式間の差を強調しているので、視覚方式を一括りにせず個別に評価すべきだ、というのが両者を合わせた妥当な解釈である。

Hsiao et al. (2009) の Table V は、方式別の平均正答率と平均所要時間を次のように報告している ([著者PDF](https://www.csie.ntu.edu.tw/~hchsiao/pub/2009_acsac.pdf))。易しいペアではどの方式も94%以上だが、難しいペアでは Flag が50%、Random Art が94%と大きく開く。同論文は Base32、Random Art、T-Flag、Flag Extension が言語に依らず速く正確だと結論している。

| 方式 | 正答率(易しいペア) | 正答率(難しいペア) | 難しいペアの最小値 | 平均時間(易/難、秒) |
|---|---|---|---|---|
| Base32 | 97% | 86% | 71.1% | 3.39 / 3.51 |
| Chinese characters | 97% | 59% | 51.4% | 4.89 / 5.01 |
| English words | 94% | 63% | 42.5% | 4.80 / 4.63 |
| Japanese characters | 98% | 57% | 39.1% | 4.64 / 5.07 |
| Korean characters | 98% | 54% | 25.7% | 4.61 / 4.92 |
| Flag | 97% | 50% | 15.1% | 3.70 / 4.28 |
| T-Flag | 98% | 85% | 70.8% | 3.99 / 4.00 |
| Flag Extension | 98% | 88% | 62.7% | 3.93 / 4.02 |
| Random Art | 98% | 94% | 60% | 4.77 / 3.21 |

Tan et al. (2017) の Table 3 は、基本8条件(両方を同時に表示して一致を確認する方式、2^60 の攻撃)の結果を次のように報告している ([著者PDF](https://joshktan.com/papers/chi17.pdf))。画像方式は比較が速いが、見逃し率は unicorn の54%から OpenSSH の10%まで開く。unicorn は Vash (p=.003) と OpenSSH Visual Host Key (p<.001) より有意に悪かった。追加条件では、16進の compare-and-select が見逃し率72%で最悪だった。攻撃を 2^80 に強めると、OpenSSH の見逃し率は25%、16進は37%に上がった。

| 方式 | 攻撃を見逃した割合 | 比較時間の中央値(秒) | 参加者数 |
|---|---|---|---|
| 16進(大文字) | 21% | 8.03 | 42 |
| 数字 | 35% | 8.09 | 43 |
| 母音子音交互 | 17% | 8.71 | 40 |
| 単語 | 14% | 6.70 | 42 |
| 文 | 6% | 7.57 | 33 |
| OpenSSH Visual Host Key | 10% | 5.51 | 42 |
| unicorn | 54% | 2.04 | 39 |
| Vash | 12% | 2.17 | 33 |

2017年ごろを境に、メッセージング研究の重心は表現形式の優劣から、利用者がそもそもセレモニーに到達できるかへ移った。Vaziripour et al. では、**認証セレモニーを見つけて完了できた割合は平均14%にとどまり、説明を加えると79%に上がった** ([USENIX](https://www.usenix.org/conference/soups2017/technical-sessions/presentation/vaziripour))。Shirvanian et al. は遠隔検証で Telegram の画像コードが SUS 45.53、WhatsApp の数字コードが 53.78 と、どちらも低い評価だったと報告した ([arXiv](https://arxiv.org/pdf/1707.05285))。視覚表現を改良するだけでは実利用の安全性は上がりにくい。

ブロックチェーン分野では、先頭と末尾の文字が一致する偽アドレスを使うアドレスポイズニングが計測され、**6,633件の被害で少なくとも8,380万ドルの損失**が報告されている ([Tsuchiya et al. 2025](https://www.usenix.org/conference/usenixsecurity25/presentation/tsuchiya))。これは部分プリイメージの脅威モデルが現実化した例である。しかしIdenticonがこの攻撃を防ぐのか、かえって助長するのかを測った研究はない。ウォレットベンダの「入力ミスを減らす」という説明は製品資料であって検証結果ではない ([AirGap](https://support.airgap.it/airgap-wallet/identicons))。

| 著者(年) | 題名 | 区分・掲載先 | DOI/URL | 要旨 | 検証 |
|---|---|---|---|---|---|
| Sergej Dechand, Dominik Schürmann, Karoline Busse, Yasemin Acar, Sascha Fahl, Matthew Smith (2016) | An Empirical Study of Textual Key-Fingerprint Representations | 査読。25th USENIX Security Symposium, pp. 193–208 | [USENIX](https://www.usenix.org/conference/usenixsecurity16/technical-sessions/presentation/dechand) | 1,047人で6種のテキスト表現を比較。文ベースが攻撃検知率と主観評価で最良。画像方式は対象外 | 確認済 |
| Joshua Tan, Lujo Bauer, Joseph Bonneau, Lorrie Faith Cranor, Jeremy Thomas, Blase Ur (2017) | Can Unicorns Help Users Compare Crypto Key Fingerprints? | 査読。CHI 2017, pp. 3787–3798 | [10.1145/3025453.3025733](https://dl.acm.org/doi/10.1145/3025453.3025733)、[著者PDF](https://joshktan.com/papers/chi17.pdf) | 661人の被験者間実験で、16進、randomart、Vash、unicorn など8種を模擬攻撃下で比較 | 原典照合済(書誌は Crossref、方式別の数値は著者PDFの Table 3 で確認) |
| Lee Livsey, Helen Petrie, Siamak F. Shahandashti, Aidan Fray (2021) | Performance and Usability of Visual and Verbal Verification of Word-based Key Fingerprints | 査読。HAISA 2021 (IFIP AICT vol. 613), pp. 199–210 | [arXiv:2106.01131](https://arxiv.org/pdf/2106.01131)、[White Rose](https://eprints.whiterose.ac.uk/174948) | 62人で単語ベースのフィンガープリントを目視比較と口頭比較で評価。目視は誤り検出に強く、口頭は負荷が低い | 確認済 |
| Lee Livsey (2023) | 題名未確認(上記を発展させた博士論文、University of York) | 学位 | [White Rose eTheses](https://etheses.whiterose.ac.uk/33714) | 目視検証のほうが効率的でユーザビリティが高いと報告 | 一部未確認(題名) |
| Turner, Shahandashti, Petrie (2023) | The Effect of Length on Key Fingerprint Verification Security and Usability | 査読。ARES 2023 | [arXiv:2306.04574](https://arxiv.org/html/2306.04574v2) | 162人で数字フィンガープリントの長さの影響を調査。Signal と WhatsApp の実効的な安全性は意図より低いと報告 | 一部未確認(著者のフルネーム) |
| Maliheh Shirvanian, Nitesh Saxena, Jesvin James George (2017) | On the Pitfalls of End-to-End Encrypted Communications: A Study of Remote Key-Fingerprint Verification | 査読。ACSAC 2017 | [arXiv:1707.05285](https://arxiv.org/pdf/1707.05285) | 実アプリの数字・画像コードを遠隔と近接で評価。遠隔では大半の方式が低成績 | 確認済(方式別の誤受理率は未取得) |
| Elham Vaziripour ほか (2017) | Is that you, Alice? A Usability Study of the Authentication Ceremony of Secure Messaging Applications | 査読。SOUPS 2017, pp. 29–47 | [USENIX](https://www.usenix.org/conference/soups2017/technical-sessions/presentation/vaziripour) | 36組で WhatsApp、Viber、Facebook Messenger を調査。完了率は14%から79%へ | 一部未確認(共著者の全氏名) |
| Vaziripour ほか (2019) | I Don't Even Have to Bother Them! Using Social Media to Automate the Authentication Ceremony in Secure Messaging | 査読。CHI 2019 | [著者PDF](https://zappala.byu.edu/pubs/social-auth-chi-2019.pdf) | Signal でソーシャル認証によりセレモニーを自動化 | 一部未確認(共著者と詳細結果) |
| Amir Herzberg, Hemi Leibowitz, Kent Seamons, Elham Vaziripour, Justin Wu, Daniel Zappala (2021) | Secure Messaging Authentication Ceremonies Are Broken | 雑誌記事。IEEE Security & Privacy 19(2), pp. 29–37 | 10.1109/MSEC.2020.3039727、[リポジトリ](https://cris.biu.ac.il/en/publications/secure-messaging-authentication-ceremonies-are-broken/) | 手動のセレモニーを完了しない限り、乗っ取られたサーバに対して脆弱と主張 | 原典照合済(Crossref で著者6名を確認) |
| Mashari Alatawi, Nitesh Saxena (2023) | SoK: An Analysis of End-to-End Encryption and Authentication Ceremonies in Secure Messaging Systems | 査読。ACM WiSec '23 | 10.1145/3558482.3581773、[PDF](https://nsaxena.engr.tamu.edu/wp-content/uploads/sites/238/2023/10/3558482.3581773.pdf) | E2EEと認証セレモニーの体系化。単語・文ベースが16進・数字より攻撃に強いと整理 | 確認済 |
| Matthias Fassl, Katharina Krombholz (2023) | Why I Can't Authenticate — Understanding the Low Adoption of Authentication Ceremonies with Autoethnography | 査読。CHI 2023, pp. 1–15 | [10.1145/3544548.3581508](https://dl.acm.org/doi/10.1145/3544548.3581508) | セレモニーが普及しない理由をオートエスノグラフィで分析。Telegram の絵文字比較に言及 | 原典照合済(Crossref) |
| Matthias Fassl (2018) | Usable Authentication Ceremonies in Secure Instant Messaging | 学位(Diplomarbeit, TU Wien) | [TU Wien](https://repositum.tuwien.at/bitstream/20.500.12708/1817/2/Fassl%20Matthias%20-%202018%20-%20Usable%20authentication%20ceremonies%20in%20secure%20instant...pdf) | 利用者は認証セレモニーの存在を知らなかったと報告 | 確認済 |
| Maximilian Häring ほか (2024) | Can Johnny be a whistleblower?(副題未確認) | 査読。SOUPS 2024 | [USENIX](https://usenix.org/conference/soups2024/presentation/haring) | Signal のソーシャル認証のユーザスタディ | 一部未確認(副題と結果) |
| Uzun, Karvonen, Asokan (2007) | Usability Analysis of Secure Pairing Methods | 査読。Financial Cryptography and Data Security / USEC'07, pp. 307–324 | [10.1007/978-3-540-77366-5_29](https://rd.springer.com/chapter/10.1007/978-3-540-77366-5_29) | デバイスペアリング方式の比較ユーザビリティ評価 | 確認済(結果数値は未取得) |
| Kainda, Flechais, Roscoe (2009) | Usability and Security of Out-Of-Band Channels in Secure Device Pairing Protocols | 査読。SOUPS 2009 | [PDF](https://cups.cs.cmu.edu/soups/2009/proceedings/a11-kainda.pdf) | 画像やメロディによる compare-and-confirm を含む方式を比較 | 確認済(参加者数と失敗率は未取得。著者順に揺れあり) |
| Kobsa ほか (2009) | Serial hook-ups: a comparative usability study of secure device pairing methods | 査読。SOUPS 2009 | [PDF](https://cups.cs.cmu.edu/soups/2009/proceedings/a10-kobsa.pdf) | 11種のペアリング方式を比較 | 一部未確認(共著者) |
| Kumar, Saxena, Tsudik, Uzun (2009) | Caveat Emptor: A Comparative Study of Secure Device Pairing Methods | 査読。IEEE PerCom 2009 | [関連PDF](https://nsaxena.engr.tamu.edu/wp-content/uploads/sites/238/2019/12/kstu-pmc.pdf) | ペアリング方式の比較研究 | 一部未確認(参考文献リスト上でのみ確認。内容未確認) |
| Shixuan Guan, Kai Li (2024) | Characterizing Ethereum Address Poisoning Attack | 査読。ACM CCS 2024 | [NSF PAR](https://par.nsf.gov/servlets/purl/10580433) | 正規アドレスに酷似したアドレスを使う攻撃の特徴づけ | 確認済(数値は未取得) |
| Tsuchiya, Dong, Soska, Christin (2025) | Blockchain Address Poisoning | 査読。USENIX Security 2025 | [USENIX](https://www.usenix.org/conference/usenixsecurity25/presentation/tsuchiya)、[arXiv:2501.16681](https://arxiv.org/html/2501.16681v2) | そっくりアドレス攻撃の計測。6,633件、8,380万ドル以上の損失 | 一部未確認(著者は姓のみ。Identicon評価を含むかは未確認) |
| Shixuan Guan, Kai Li (2025) | Ethereum Crypto Wallets under Address Poisoning: How Usable and Secure Are They? | プレプリント | [arXiv:2508.12107](https://arxiv.org/html/2508.12107v1) | 53のウォレットを評価。明示的な警告を出したのは3つ。Identiconの評価は含まない | 一部未確認(査読付き掲載先) |
| Ulrich Gallersdörfer, Florian Matthes (2020) | AuthSC: Mind the Gap between Web and Smart Contracts | プレプリント | [arXiv:2004.14033](https://arxiv.org/abs/2004.14033) | TLS証明書でスマートコントラクトをドメイン名に結びつける。関連研究で Blockies に言及 | 一部未確認(Blockies への言及は再検索で再確認できず。査読付き掲載先) |
| Jonas Ebel (2021) | Augmenting the MetaMask-Wallet with Domain Name based Authentication of Ethereum Accounts | 学位(Master's Thesis, TU München) | [TUM sebis](https://www.cs.cit.tum.de/sebis/student-theses-guided-research/completed-theses-guided-research/2021/masters-thesis-jonas-ebel/) | ドメイン名ベースの認証を MetaMask に追加。40名の実験でアドレスの正当性判断が有意に改善 | 一部未確認(Identiconの扱い。一方の調査は背景として扱うとし、他方は未確認とする) |
| Enka Blanchard, Ted Selker, Alan T. Sherman, Levi Gabasova, Mehdi Bouhamidi, Ryan Robucci (2026) | Usable String Matching by Humans through Overlaid Presentation: Turning Syntactic Tasks into Perceptual Tasks | プレプリント | [arXiv:2610.39084](https://arxiv.org/pdf/2610.39084) | 文字列を重ねて提示すると並置より速く、長い文字列で正確と報告。画像化は扱わない | 原典照合済(arXivのページ。査読状況は未確認) |
| Mashari Alatawi, Md Shahidur Rahaman, Nitesh Saxena (2026) | Stress Testing Social Media Authentication Ceremonies of End-to-End Encrypted Messaging with Ephemeral Fake Accounts | プレプリント | [arXiv:2611.36380](https://arxiv.org/pdf/2611.36380) | 短命の偽アカウント攻撃で、参加者は93.33%の試行で攻撃者を受け入れた | 原典照合済(arXivのページ。査読状況は未確認) |
| Subin Song, Taekyoung Kwon (2026) | DKVE: Decentralized Key Validation for End-to-End Encrypted Messaging | プレプリント | [arXiv:2606.26486](https://arxiv.org/pdf/2606.26486) | 鍵検証プロトコルの提案。可視化の要素はない | 原典照合済(arXivのページ。査読状況は未確認) |
| Yuyang Qin, Haihan Duan (2026) | "What I Sign Is Not What I See": Towards Explainable and Trustworthy Cryptocurrency Wallet Signatures | プレプリント | [arXiv:2601.16751](https://arxiv.org/abs/2601.16751) | ウォレット署名の説明に関する研究(N=128)。Identiconは評価していない | 原典照合済(arXivのページ。査読状況は未確認) |

周辺文献として、絵文字を認証に使う Kraus ほか "On the Use of Emojis in Mobile Authentication" (2017) と Seitz ほか "The Bird is the Word: A Usability Evaluation of Emojis inside Text Passwords" (OzCHI 2017) がある ([Kraus PDF](https://www.uni-ulm.de/fileadmin/website_uni_ulm/iui.inst.100/institut/Papers/Prof_Weber/2017/kraus2017ontheuseofemojis.pdf); [Seitz PDF](https://www.mmi.ifi.lmu.de/pubdb/publications/pub/seitz2017ozchi-emojipasswords/seitz2017ozchi-emojipasswords.pdf))。どちらもパスワード代替の研究で、鍵フィンガープリントの比較ではない。知覚ハッシュへの衝突攻撃を扱う "Adversarial collision attacks on image hashing functions" ([arXiv:2011.09473](https://arxiv.org/pdf/2011.09473)) と "Black-box Collision Attacks on Widely Deployed Perceptual Hash Functions" ([IACR ePrint 2024/1869](https://eprint.iacr.org/2024/1869)) は、画像からハッシュを作る方向の研究であり、ハッシュから画像を作るIdenticonとは逆向きである。両者の著者名は未確認である。

## 可視化とHCIでは、Identiconは主題でなく手がかりとして現れる

情報可視化側の直接の先行研究は VisualIDs である。Lewis らは、アイコンが内容を反映しなくても、固有で安定していれば探索が速くなるという立場をとった ([プロジェクトページ](https://scribblethink.org/Work/VisualIDs/visualids.html))。これはIdenticonの設計根拠としてそのまま引用できる。対案は内容由来のアイコンで、Semanticons は二つの心理物理実験で探索時間の短縮と記憶成績の向上を報告した ([Eurographics Digital Library](https://diglib.eg.org/handle/10.2312/CGF.v24i3pp647-656))。「識別子のハッシュ由来」と「内容由来」という軸で見ると、Identiconは前者の最も単純な実装にあたる。IEEE VIS、TVCG、EuroVis でIdenticonを主題とする論文は見つからなかった。

セキュリティ応用では、Random Art が Déjà Vu を経て Dynamic Security Skins に受け継がれた。サーバが取引ごとに抽象画像を生成してブラウザの外観に反映させ、利用者がサーバの正当性を目で確かめる方式である ([著者PDF](https://people.eecs.berkeley.edu/~tygar/papers/Phishing/Battle_against_phishing.pdf))。一方、パスワード欄の視覚ハッシュである Chroma-Hash と HashMask を評価した査読論文は見つからなかった。

ソーシャルコンピューティングでは、Identiconは独立変数ではなく観測上の手がかりとして使われている。Terrell et al. は GitHub のプルリクエスト受理率を分析する際、Identiconを使っていることを「ジェンダー中立なプロフィール」の判定条件の一つにした ([本文PDFのミラー](https://huang.isis.vanderbilt.edu/cs8395/paper/genderpull.pdf))。画像のファイルサイズ、寸法、色深度などからIdenticonを機械的に判別し、プルリクエストを1回以上行った利用者のうち213,882人がプロフィール画像、104,648人がIdenticonだった。ジェンダー中立なプロフィールは、Identiconを使い、名前からも判定者パネルからも性別を推測できないものと定義されている。外部の貢献者では、性別が識別可能な場合に女性の受理率が12.0%、男性が3.8%下がった。Ford et al. は42名の視線計測で、アバター画像などの社会的シグナルが本人の自覚より多く注視されていることを示した ([Microsoft Research](https://www.microsoft.com/en-us/research/publication/beyond-the-code-itself-how-programmers-really-look-at-pull-requests/))。デフォルトのIdenticonのままの利用者が信頼されにくいかを検証した査読研究は見つからなかった。

プライバシーについては、査読論文ではなく発表とブログが主な記録である。Gravatar はメールアドレスのソルトなしMD5を検索キーにするため逆引きでき、Bongard は**ハッシュの45%をメールアドレスに復元**してみせた ([Wordfence](https://www.wordfence.com/blog/2016/12/gravatar-advisory-protect-email-address-identity/))。2020年にはスクレイピングで1億6700万件が収集され、うち1億1400万件のハッシュが解読された ([Have I Been Pwned](https://haveibeenpwned.com/breach/gravatar))。問題の本質は画像からの逆算ではなく、入力空間の小さい識別子をソルトなしでハッシュすることにある。IPv4アドレス由来のIdenticonにも同じ懸念が指摘されているが、これは Wikipedia のトークページ上の議論であり、確立した研究結果ではない ([Talk:Identicon](https://en.wikipedia.org/wiki/Talk:Identicon))。

| 著者(年) | 題名 | 区分・掲載先 | DOI/URL | 要旨 | 検証 |
|---|---|---|---|---|---|
| J. P. Lewis, R. Rosenholtz, N. Fong, U. Neumann (2004) | VisualIDs: automatic distinctive icons for desktop interfaces | 査読。ACM Transactions on Graphics 23(3) (SIGGRAPH 2004) | 10.1145/1015706.1015739、[PDF](https://scribblethink.org/Work/visualids.pdf) | ファイルごとに固有の外観を自動生成する。識別子のハッシュ由来で、内容とは無関係 | 確認済(実験数値は未取得) |
| V. Setlur, C. Albrecht-Buehler, A. Gooch, S. Rossoff, B. Gooch (2005) | Semanticons: Visual Metaphors as File Icons | 査読。Computer Graphics Forum 24(3) (Eurographics 2005), pp. 647–656 | [10.1111/j.1467-8659.2005.00889.x](https://diglib.eg.org/handle/10.2312/CGF.v24i3pp647-656) | ファイル名・場所・内容から関連画像を検索し、様式化してアイコンにする | 確認済 |
| L. Wei, E. Keogh, X. Xi, S. Lonardi (2005) | Integrating Lite-Weight but Ubiquitous Data Mining into GUI Operating Systems | 査読(ジャーナル)。Journal of Universal Computer Science 11(11), pp. 1820–1834 | [10.3217/jucs-011-11-1820](https://www.jucs.org/jucs_11_11/integrating_lite_weight_but.html) | ファイル内容を反映する自動生成アイコン。次項の先行版 | 確認済 |
| E. Keogh, L. Wei, X. Xi, S. Lonardi, J. Shieh, S. Sirowy (2006) | Intelligent Icons: Integrating Lite-Weight Data Mining and Visualization into GUI Operating Systems | 査読。IEEE ICDM 2006, pp. 912–916 | [BibTeX](https://www.cs.ucr.edu/~stelo/bibitems/KWXLSS06.bib) | DNA、テキスト、心電図、テレメトリで有用性を示した内容由来アイコン | 確認済(著者順は予稿集と未照合) |
| R. Dhamija, J. D. Tygar (2005) | The Battle Against Phishing: Dynamic Security Skins | 査読。SOUPS 2005, pp. 77–88 | [PDF](https://people.eecs.berkeley.edu/~tygar/papers/Phishing/Battle_against_phishing.pdf)、[書誌](https://researchr.org/publication/DhamijaT05) | 取引ごとに生成する抽象画像でサーバを認証するアンチフィッシング方式 | 一部未確認(DOI。評価の数値は未取得) |
| R. Dhamija, J. D. Tygar (2005) | Phish and HIPs: Human Interactive Proofs to Detect Phishing Attacks | 査読。HIP 2005, LNCS 3517 | 10.1007/11427896_9、[PDF](https://www.cs.berkeley.edu/~tygar/papers/Phishing/Phish_and_HIPs.pdf) | アンチフィッシングHIPの5基準を挙げ、Dynamic Security Skins が満たすと論じる | 確認済 |
| J. Terrell, A. Kofink, J. Middleton, C. Rainear, E. Murphy-Hill, C. Parnin, J. Stallings (2017) | Gender differences and bias in open source: pull request acceptance of women versus men | 査読(ジャーナル)。PeerJ Computer Science 3:e111 | [peerj.com](https://peerj.com/articles/cs-111) | 受理率は女性78.7%、男性74.6%。Identicon使用をジェンダー中立の判定条件に使用 | 原典照合済(著者7名と DOI 10.7717/peerj-cs.111 は Crossref、Identiconの使い方は本文PDFのミラーで確認) |
| D. Ford, M. Behroozi, A. Serebrenik, C. Parnin (2019) | Beyond the Code Itself: How Programmers Really Look at Pull Requests | 査読。ICSE 2019 (Software Engineering in Society) | [Microsoft Research](https://www.microsoft.com/en-us/research/publication/beyond-the-code-itself-how-programmers-really-look-at-pull-requests/)、[PDF](https://par.nsf.gov/servlets/purl/10086703) | 42名の視線計測。注視はコード57%、技術シグナル32% | 確認済(Identiconを条件として分けたかは未確認) |
| 著者未確認 | Code Reviews in Open Source Projects: How Do Gender Biases Affect Participation and Outcomes? | プレプリント | [arXiv:2210.00139](https://arxiv.org/pdf/2210.00139) | Terrell らの知見を一部支持するが、データセット間で一様ではないと報告 | 一部未確認(著者と掲載誌) |
| Wertz(年未確認) | Proteus meets Eris? Understanding the influence of pseudonymous self-representation on instant messenger discussions(関連論文題名) | 学位(博士論文, Boston University) | [OpenBU](https://open.bu.edu/items/69953134-33dc-45bb-aad5-7741ab8c4820) | 割り当てたユーザ名とアバターが政治的討議の攻撃性に与える影響を測定 | 一部未確認(著者フルネーム、年、掲載先。アバターがIdenticonかは未確認) |
| D. Bongard (2013) | De-anonymizing Members of French Political Forums | 発表(PasswordsCon 2013、非査読) | [スライド](https://es.slideshare.net/ketaman/deanonymizing-members-of-french-political-forums-passwords13) | Gravatar ハッシュからメールアドレスを復元する実演 | 一部未確認(題名はスライドURLによる) |
| Reardon, Egelman, Bamberger, McGrane(年未確認) | 題名未確認 | 法学ジャーナル。Yale Journal of Law & Technology 28, p. 432 | [PDF](https://yjolt.org/sites/default/files/reardonegelmanbambergermcgrane_28yalejltech432.pdf) | レインボーテーブルでハッシュ化メールアドレスの過半数を再識別。Gravatar特化ではない | 一部未確認(題名と年) |
| 著者未確認 (2024) | Unmasking the Security and Usability of Password Masking | 査読。CCS 2024 | [Georgia Tech](https://authenticationresearch.cc.gatech.edu/masking.html) | 600名で5種のパスワードマスキングを比較 | 一部未確認(著者。視覚ハッシュ条件を含むかは未確認) |
| r1ch(年未確認) | Gravatar Considered Harmful | ブログ | [r1ch.net](https://r1ch.net/blog/gravatar-considered-harmful) | ソルトなしMD5の総当たりによる逆引きを指摘 | 確認済 |
| Mozilla Add-ons 掲載 | Visual Hashing | ソフトウェア | [Add-ons](https://addons.mozilla.org/en-GB/firefox/addon/visual-hashing-webext) | パスワード欄の背景を4色の列に変えて打ち間違いに気づかせる | 確認済 |

このほか、EthClipper 論文 ([arXiv:2108.14004](https://ar5iv.labs.arxiv.org/html/2108.14004)) は、改変アドレスの誤承認率が視覚的類似度と強く相関するという小規模実験を引用している。直近の入力文字のハッシュを記号で示すマスキング方式を記した Springer の章 ([Springer](https://www.springermedizin.at/chapter/10.1007/978-3-030-22351-9_5)) もあるが、題名と著者は未確認である。

## 日本の研究は1グループの発表のみで、多くの領域が未踏のまま残る

「identicon」を題名に含む日本の研究は、名古屋工業大学の安田・佐久間・加藤による一連の発表(情報処理学会全国大会 2024、FIT2025、IEEE GCCE 2025)だけが確認できた。以下は FIT2025 の内容である。本文によれば、identicon を「文字列から変換されたハッシュ値を色とドットパターンに対応付けた5×5ドットのアイコン」と定義し、GitHub のブログを引いている。identicon-model はそれを人型の3Dモデルに拡張したものである。ただし実験のアバタはハッシュから生成したものではなく、参加者がパーツと色を選んで作成した。つまり Identicon の形式を借りたパーツ組み合わせ型アバタである。追加で行ったサイト内検索では、J-STAGE は「identicon」「アイデンティコン」「ハッシュ可視化」「ビジュアルハッシュ」がいずれも0件、CiNii Research は「identicon」が3件(下表)で「アイデンティコン」「視覚的ハッシュ」「ビジュアルハッシュ」が0件、情報処理学会電子図書館は「アイデンティコン」「ビジュアルハッシュ」「視覚的ハッシュ」「ハッシュ可視化」が0件だった。CiNii の「ハッシュ可視化」、J-STAGE の「視覚的ハッシュ」、情報処理学会電子図書館の「identicon」は結果を確認できていない。一般のWeb検索に現れたのは別概念の知覚ハッシュ研究と、Qiita などの実装解説だった ([Qiita](https://qiita.com/pira/items/dd4057ef499154968f69))。英語論文では Hsiao et al. (2009) の共著者に Hiroaki Kikuchi が含まれる。

| 著者(年) | 題名 | 区分・掲載先 | URL | 要旨 | 検証 |
|---|---|---|---|---|---|
| 安田隆哉, 佐久間拓人, 加藤昇平 (2025) | identicon-modelアバタの個人嗜好性の分析 | 会議発表。第24回情報科学技術フォーラム (FIT2025), CJ-001, 第3分冊 pp. 59–62 | [PDF](https://www.ieice.org/publications/conference-FIT-DVDs/FIT2025/data/html/program/pdf/CJ-001.pdf) | 大学生11名が作成したアバタを分析し、条件をまたぐ嗜好・自己表象の一貫性を検証。前報は同著者「identicon-modelを用いたアバタ作成のための探索的デザイン補助キャラクター作成インタフェース」(情報処理学会 第86回全国大会, 2024, pp. 149–150) | 原典照合済(定義、著者、参加者数を本文で確認) |
| 安田隆哉, 佐久間拓人, 加藤昇平 (2024) | identicon-modelを用いたアバタ作成のための探索的デザイン補助キャラクター作成インタフェース | 会議発表。情報処理学会 第86回全国大会講演論文集 2024(1), pp. 149–150 | [情報処理学会電子図書館](https://ipsj.ixsq.nii.ac.jp/records/236689) | FIT2025 の前報。identicon-model によるアバタ作成インタフェース | 確認済(CiNii の書誌。本文未確認) |
| Ryuya Yasuda, Takuto Sakuma, Shohei Kato (2025) | Analysis of Personal Color and Shape Preferences in Identicon-Model Avatars | 会議発表。2025 IEEE 14th Global Conference on Consumer Electronics (GCCE), pp. 1442–1443 | 10.1109/gcce65946.2025.11274825、[CiNii](https://cir.nii.ac.jp/crid/1871434918599707392) | identicon-model アバタの色と形の嗜好の分析(英語発表) | 確認済(CiNii の書誌。本文未確認) |
| Ko Miyazaki, Haruaki Tamada (2019) | Identifying Users in the Bridging Service Between Two Different Chat Services Using User Icons | Springer 刊(掲載書名は未確認) | 10.1007/978-3-030-22219-2_29、[CiNii](https://cir.nii.ac.jp/crid/1874242817985529472) | 2つのチャットサービスの橋渡しで、ユーザアイコンにより利用者を識別する | 一部未確認(掲載書名。Identiconとの関わり方は本文未確認) |
| 同グループとされる (2025) | 性格印象空間における自己表象キャラクターの分布傾向 | 会議発表(査読なし)。第30回日本バーチャルリアリティ学会大会, 1F1-09 | [PDF](https://conference.vrsj.org/ac2025/program/doc/1F1-09.pdf) | 髪型と髪色で生成したキャラクター画像の印象評価と自己表象の対応づけ | 一部未確認(著者。identicon の語は確認できず) |
| 著者未確認 | A Study on the Impression that the Default Profile Icon of the SNS Application Gives to User | CiNii Research 収録 | [CiNii](https://cir.nii.ac.jp/crid/1390001288151244288?lang=en) | SNSのデフォルトプロフィールアイコンが与える印象の研究 | 一部未確認(英語題名のみ確認。日本語題名、著者、年、掲載誌) |
| 著者未確認 (1993) | The Dynamic-Icon For the Purpose Of User Recognition (1)(2) | 会議発表。情報処理学会 全国大会 | [CiNii](https://cir.nii.ac.jp/crid/1050011097141136768) | 動的アイコンの試作と評価。Identiconとは無関係の周辺文献 | 一部未確認(著者) |

探索したが見つからなかった主題も記録しておく。Park型Identicon、GitHub Identicon、Blockies、Jazzicon、MonsterID、Wavatar、RoboHash を対象とするユーザ実験や攻撃分析の査読論文は見つからなかった。Telegram の絵文字フィンガープリントや Matrix の絵文字SAS を評価したユーザスタディ、色覚特性を考慮した視覚ハッシュの評価、WaveFunctionCollapse を用いた生成方式、Secure Scuttlebutt などのP2Pシステムでの利用を扱う論文も同様である。「T-Flash」という方式名は確認できず、T-Flag の誤記とみられる。"Action Needed! Helping Users Find and Complete the Authentication Ceremony in Signal" は裏付けが取れなかったため一覧から除外した。arXiv 2107.09015(Brehmer ほか "Generative Design Inspiration for Glyphs with Diatoms")と 2403.05594(Chen ほか "An Image-based Typology for Visualization")は題名と著者を確認したが、どちらもハッシュ由来の図形を扱わず、関連はない。Herzberg と Leibowitz による4アプリのユーザ調査は、二次文献で言及されるだけで題名を確認できていない ([Alatawi & Saxena SoK](https://nsaxena.engr.tamu.edu/wp-content/uploads/sites/238/2023/10/3558482.3581773.pdf))。

### 追加検索で見つかった候補(本文未確認)

Google Scholar の代わりに、Semantic Scholar と OpenAlex の検索APIで補足調査を行った。Identicon、Blockies、Jazzicon の図形を直接評価・分析した論文は、この範囲でも見つからなかった。ただし Google Scholar の被引用内検索ができていないので、存在しないとは言えない。以下は題名だけを確認した候補であり、Identiconをどう扱うかは本文未確認である。

- **Tan et al. (2017) を引用する文献(81件中)**: "Interface Illusions: Uncovering the Rise of Visual Scams in Cryptocurrency Wallets" (2024)。ブラジルのグループによる "hashify: Uma Ferramenta para Visualização de Hashes com Animações" (2020)、"Análise de Desempenho de uma Ferramenta para Visualização de Hashes em Dispositivos Móveis" (2021)、"Utilização de Animações para Comparação de Hashes em Votação Eletrônica via Internet" (2022)。
- **題名または要旨に identicon を含む文献(OpenAlex、2007年以降、4件)**: 前掲の Yasuda ほか (2025) と Miyazaki & Tamada (2019) のほかは、Zenodo の作品記録 (DOI 10.5281/zenodo.18879926) と、デザイン分野の博士論文 (2024, DOI 10.25916/sut.26294128) だけだった。
- **全文に identicon を含む文献(OpenAlex、42件)**: 大半は無関係か、Identiconを道具として使うだけに見える。強化学習・意思決定の心理実験の論文群(例: "The functional form of value normalization in human reinforcement learning", 2023, DOI 10.7554/elife.83891)は、Identiconを実験刺激に使っている可能性がある。ほかに "Quantifying the Effects of Age-Related Stereotypes on Online Social Conformity" (2021, DOI 10.1007/978-3-030-85610-6_26)、博士論文 "Image-based Authentication" (2019, DOI 10.25148/etd.fidc007073)、Terrell らの系統の "Are Code Review Processes Influenced by the Genders of the Participants?" (2021, arXiv 2108.07774) がある。前掲の arXiv:2210.00139 は "Code reviews in open source projects: how do gender biases affect participation and outcomes?" (2023, DOI 10.1007/s10664-023-10324-9) として出版されている。

## Conclusion

この文献群が示すのは、Identiconという名前が学術的にはほぼ空白地帯だということである。区別可能なビット数、近似衝突の生成コスト、人による見逃し率という三つの指標は、CEAL と Tan et al. によって測定の枠組みが整っている。それを Blockies、Jazzicon、GitHub Identicon に当てはめた研究は存在しない。アドレスポイズニングの被害が計測され、類似 Blockies の総当たり生成が実務者によって実証済みである以上、この組み合わせは最も実りの見込める研究課題である。絵文字フィンガープリントと色覚アクセシビリティも、実装が研究に先行している。

文献リストとして使う際は、次の順で補強するのが効率的である。まず Perrig & Song (1999)、Hsiao et al. (2009)、Tan et al. (2017)、VisualIDs (2004) の被引用文献を Google Scholar か Semantic Scholar でたどる。次に J-STAGE、情報処理学会電子図書館、CiNii で SCIS や CSS の予稿を直接検索する。本レポートで「一部未確認」とした項目は、引用の前に原典で照合する必要がある。Google Scholar での被引用文献の調査は、自動アクセス検知に阻まれて完了していない(Perrig & Song 1999 の被引用数が384件であることだけ確認した)。
