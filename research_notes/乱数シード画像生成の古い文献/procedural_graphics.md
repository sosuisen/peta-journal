# Classic computer-graphics literature (c. 1968–2000) on stochastic / procedural generation from pseudo-random numbers or seeds

Method note (read first):
- Direct page fetches were mostly not possible in this session (e.g. `dblp.uni-trier.de` failed to resolve: it is outside the session's allowed network domains). Verification therefore rests on **web-search result summaries** of the cited pages, not on reading the full texts. Abstract-level content is confirmed; fine detail inside the papers is not.
- Labels: **[PR]** peer-reviewed paper, **[BOOK]**, **[CHAPTER]** book chapter / course notes, **[TR]** technical report/memo, **[GAME]** software or game (primary non-academic source), **[WEB]** web project, **[2ndary]** later secondary/historical source.
- "DOI unconfirmed" = the DOI did not appear in any search result this session. Where I give such a DOI it is from memory and is marked so; check it before citing.
- Statements in "Inferences" are my own reading/background knowledge and were NOT confirmed from a source in this session.

## 1. Fractal and stochastic modelling (fBm, terrain, IFS)

### Takeaway
The lineage runs Mandelbrot & Van Ness 1968 (fBm as a stochastic process) → Carpenter 1980 / Fournier–Fussell–Carpenter 1982 (cheap recursive-subdivision approximation for rendering) → Voss 1985 and Peitgen & Saupe 1988 (catalogue of generation algorithms) → Miller 1986 and Musgrave–Kolb–Mace 1989 (better terrain), with Barnsley's IFS as a parallel "random iteration" line. All confirmed to exist; a few DOIs/ISBNs could not be confirmed.

### Cited Findings
- **Mandelbrot, B. B. & Van Ness, J. W. (1968). "Fractional Brownian motions, fractional noises and applications." SIAM Review 10(4): 422–437. doi:10.1137/1010093. [PR]** Defines the fBm family of Gaussian random processes that later became the statistical model for synthetic terrain and clouds. — [Wikipedia: Fractional Brownian motion](https://www.wikipedia.org/wiki/Fractional_Brownian_motion); scanned copy at [UCSD](https://courses.physics.ucsd.edu/2016/Spring/physics235/Mandelbrot%20Van%20Ness.pdf)
- The term "fractional Brownian motion" was coined in that paper, though the process itself had been introduced earlier by Kolmogorov. — [Taqqu, "Benoît Mandelbrot and Fractional Brownian Motion", arXiv:1302.5237](https://arxiv.org/pdf/1302.5237)
- **Carpenter, L. (1980). "Computer rendering of fractal curves and surfaces." SIGGRAPH '80 (Computer Graphics 14(3), special issue, July 1980). [PR]** Page numbers conflict between sources ("pp. 9–15" in the Reyes paper's reference list vs. "109" on researchr); DOI not confirmed. — [SIGGRAPH History Archives](https://history.siggraph.org/?p=106437); [researchr](https://researchr.org/publication/Carpenter80)
- **Fournier, A., Fussell, D. & Carpenter, L. (1982). "Computer rendering of stochastic models." Communications of the ACM 25(6): 371–384. doi:10.1145/358523.358553. [PR]** Models natural irregular objects such as terrain as sample paths of stochastic processes, and gives a fast approximation to fBm that lets a surface be computed to arbitrary levels of detail without enlarging the database. The paper and a separate Carpenter paper were both SIGGRAPH 1980 submissions accepted for CACM. — [CACM](https://cacm.acm.org/research/computer-rendering-of-stochastic-models); [scilit record](https://scilit.com/publications/984cce9c0694cd79b1acf1d0b4caf70b)
- A related item exists: "Stochastic modeling in computer graphics" by Fournier and Fussell (SIGGRAPH). Year/pages not confirmed here. — [SIGGRAPH History Archives](https://history.siggraph.org/?p=106436)
- **Voss, R. F. (1985). "Random fractal forgeries." In R. A. Earnshaw (ed.), Fundamental Algorithms for Computer Graphics, NATO ASI Series F17, Springer-Verlag, Berlin. [CHAPTER]** Reviews fractal dimension and self-affinity and then the specific generators: independent cuts, Fourier filtering, midpoint displacement, successive random additions, Weierstrass–Mandelbrot random function. Exact page range not confirmed (one excerpt shows p. 806). — [SIGGRAPH History Archives (Musgrave et al. reference list)](https://history.siggraph.org/?p=119354); [scilit](https://scilit.com/publications/d113633179863f0e87bcb5a904d23c1b)
- The phrase "random fractal forgeries" is credited to Voss (IBM T. J. Watson) by the `ppmforge` Unix tool's man page; `ppmforge` is itself a long-lived seed-driven generator of fractal planets/clouds. — [ppmforge man page](https://manpages.ubuntu.com/manpages/trusty/man1/ppmforge.1.html)
- **Peitgen, H.-O. & Saupe, D. (eds.) (1988). The Science of Fractal Images. Springer-Verlag New York. [BOOK]** Contributors include Barnsley, Devaney, Mandelbrot and Voss. Springer currently lists reprint ISBNs 978-1-4612-8349-2 (softcover) and 978-1-4612-3784-6 (eBook); the original 1988 hardcover ISBN was not confirmed. — [Springer](https://www.springer.com/de/book/9781461283492)
- **Miller, G. S. P. (1986). "The definition and rendering of terrain maps." SIGGRAPH '86, Computer Graphics 20(4): 39–48. doi:10.1145/15886.15890. [PR]** (Cambridge University Engineering Department.) — [SIGGRAPH History Archives](https://history.siggraph.org/?p=116021); [scilit](https://scilit.net/publications/ed4b09501f28dd1fa426ec6b3d13dbe0)
- **Musgrave, F. K., Kolb, C. E. & Mace, R. S. (1989). "The synthesis and rendering of eroded fractal terrains." SIGGRAPH '89, pp. 41–50. [PR]** DOI not confirmed. — [SIGGRAPH History Archives](https://history.siggraph.org/?p=119354); [researchr](https://researchr.org/publication/MusgraveKM89)
- **Barnsley, M. F. & Demko, S. (1985). "Iterated function systems and the global construction of fractals." Proc. Royal Society of London A 399: 243–275. [PR]** Presents IFS as a unified way of generating a broad class of fractals. — [scilit](https://scilit.com/publications/609384c8faed644b9add1cba935dba50)
- **Demko, S., Hodges, L. & Naylor, B. (1985). "Construction of fractal objects with iterated function systems." SIGGRAPH '85, Computer Graphics 19(3): 271–278. [PR]** Applies IFS theory to geometric modelling. — [SIGGRAPH History Archives](https://history.siggraph.org/?p=107416); [scilit](https://scilit.com/publications/1ac62f594d3fca27ee693310a5893171)
- **Barnsley, M. F. (1988). Fractals Everywhere. Academic Press. [BOOK]** Popularised IFS; the IFS concept itself was introduced by Hutchinson in 1981; the usual rendering algorithm is called the "chaos game". — [Wikipedia: Iterated function system](https://en.wikipedia.org/wiki/Iterated_function_system)

### Inferences
- Fournier–Fussell–Carpenter is the most relevant single "seed" paper in this group: as I recall it, the paper discusses making the random displacements a reproducible function of position (so that adjacent patches and repeated frames agree), which is the academic root of "same seed → same landscape". The search summaries confirm only the "arbitrary level of detail without increasing the database" claim, so this needs checking against the paper text.
- The chaos game is the odd one out: the random numbers choose which map to apply, but the attractor (the image) is the same whatever the seed. Randomness there is a rendering device, not a content parameter.
- Miller 1986 and Musgrave et al. 1989 are, from memory, respectively a critique of midpoint displacement's creasing artefacts (with a square-square subdivision alternative) and noise-synthesis terrain plus hydraulic/thermal erosion. Not confirmed this session.

### Gaps
- **Mandelbrot, The Fractal Geometry of Nature (W. H. Freeman, 1982)**: no search result this session confirmed the bibliographic record (publisher, ISBN). The book certainly exists and is cited throughout the above papers, but treat publisher/ISBN as unverified here.
- Carpenter 1980 page range and DOI; Musgrave et al. 1989 DOI; Voss 1985 page range; 1988 ISBN of Peitgen & Saupe.
- Whether Barnsley's book itself uses the term "chaos game" was not confirmed from the book.

## 2. Noise and procedural texture; statistical texture synthesis

### Takeaway
SIGGRAPH 1985 is the pivot: Peachey, Perlin and Gardner appear on consecutive pages (279–304) of one proceedings, establishing solid texture and band-limited noise. Lewis 1989 and Worley 1996 add alternative random basis functions; Ebert et al. 1994 is the textbook. A separate image-processing line (Cross & Jain 1983, Heeger & Bergen 1995) synthesises texture by sampling/shaping random fields.

### Cited Findings
- **Cook, R. L. (1984). "Shade trees." SIGGRAPH '84, Computer Graphics 18(3): 223–231 (one bibliography says 223–232). [PR]** DOI not confirmed in search (from memory: 10.1145/800031.808602). — [SIGGRAPH History Archives](https://history.siggraph.org/?p=107464); PDF at [Pixar library](https://graphics.pixar.com/library/ShadeTrees)
- **Gardner, G. Y. (1984). "Simulation of natural scenes using textured quadric surfaces." SIGGRAPH '84, Computer Graphics 18(3): 11–20. [PR]** DOI not confirmed. — [SIGGRAPH History Archives](https://history.siggraph.org/?p=107434)
- **Gardner, G. Y. (1985). "Visual simulation of clouds." SIGGRAPH '85, Computer Graphics 19(3): 297–304 (history archive says 297–303). doi:10.1145/325165.325248. [PR]** — [scilit](https://scilit.net/publications/ed69698b603420ef50d1ab298b934fe7); [SIGGRAPH History Archives](https://history.siggraph.org/?p=107419)
- **Peachey, D. R. (1985). "Solid texturing of complex surfaces." SIGGRAPH '85, Computer Graphics 19(3): 279–286. doi:10.1145/325165.325246. [PR]** Defines texture functions over a region of 3D space instead of 2D surface coordinates; credited alongside Perlin for introducing procedural solid texture. (One search summary misattributed this paper to "Richard Greene"; the SIGGRAPH archive and the DOI record confirm Peachey, Univ. of Saskatchewan.) — [SIGGRAPH History Archives](https://history.siggraph.org/?p=107417)
- **Perlin, K. (1985). "An image synthesizer." SIGGRAPH '85, Computer Graphics 19(3): 287–296. doi:10.1145/325165.325247. [PR]** — [SIGGRAPH History Archives](https://history.siggraph.org/?p=107418); [Wikipedia: Perlin noise](https://en.wikipedia.org/wiki/Perlin_noise)
- **Perlin, K. & Hoffert, E. M. (1989). "Hypertexture." SIGGRAPH '89, Computer Graphics 23(3): 253–262. doi:10.1145/74334.74359. [PR]** — [SIGGRAPH History Archives](https://history.siggraph.org/?p=119376)
- **Lewis, J. P. (1989). "Algorithms for solid noise synthesis." SIGGRAPH '89, Computer Graphics 23(3): 263–270. doi:10.1145/74334.74360. [PR]** Two algorithms: Wiener interpolation of random values on a discrete lattice, and an efficient sparse convolution algorithm. (One index shows 10.1145/74333.74360; two others agree on 74334.) — [SIGGRAPH History Archives](https://history.siggraph.org/?p=119377); [scilit](https://scilit.com/publications/86c3d55d0b39b2f57334d1b036a5a946)
- **Worley, S. (1996). "A cellular texture basis function." SIGGRAPH '96, pp. 291–294. doi:10.1145/237170.237267. [PR]** Scatters random feature points and computes a scalar from the distances to the nth-closest points; needs no precomputation or table storage; complements Perlin noise ("Worley/cellular/Voronoi noise"). — [SIGGRAPH History Archives](https://history.siggraph.org/?p=117007); [scilit](https://scilit.com/publications/3c8dcca8c73d16bedb323d9004ceb41e)
- **Ebert, D. S., Musgrave, F. K., Peachey, D., Perlin, K. & Worley, S. (1994). Texturing and Modeling: A Procedural Approach. AP Professional (Academic Press). ISBN 0-12-228760-6. [BOOK]** c. 350 pp.; authors' page says October 1994, Elsevier's listing says 30 Sept 1994. Later editions exist (3rd ed. ISBN 978-1-55860-848-1). — [Ebert's book page](https://engineering.purdue.edu/~ebertd/book/book.html); [Elsevier](https://shop.elsevier.com/books/texturing-and-modeling/ebert/978-0-12-228760-2)
- **Turk, G. (1991). "Generating textures on arbitrary surfaces using reaction-diffusion." SIGGRAPH '91. [PR]** Builds a mesh over a polyhedral surface and simulates reaction-diffusion directly on it. DOI/pages not confirmed. — [SIGGRAPH History Archives](https://history.siggraph.org/?p=120598); [author PDF](https://faculty.cc.gatech.edu/~turk/my_papers/reaction_diffusion.pdf)
- **Witkin, A. & Kass, M. (1991). "Reaction-diffusion textures." SIGGRAPH '91, pp. 299–308. [PR]** Extends reaction-diffusion with anisotropic and spatially non-uniform diffusion. DOI not confirmed. — [SIGGRAPH History Archives](https://history.siggraph.org/?p=120599); [CMU RI](https://www.ri.cmu.edu/publications/reaction-diffusion-textures)
- **Cross, G. R. & Jain, A. K. (1983). "Markov random field texture models." IEEE Trans. PAMI 5(1): 25–39. doi:10.1109/TPAMI.1983.4767341. [PR]** Uses a binomial conditional MRF model to generate blurry, sharp, line-like and blob-like textures; synthetic microtextures resembled the real ones, regular/inhomogeneous ones did not. — [scilit](https://scilit.com/publications/8df549730e42875f10c77e6f639f6c4e); commentary by [J. P. Lewis](https://scribblethink.org/Work/Notes/crossjain.html)
- **Heeger, D. J. & Bergen, J. R. (1995). "Pyramid-based texture analysis/synthesis." SIGGRAPH '95, pp. 229–238. [PR]** Starts from a noise image and modifies it (image pyramid + histogram matching) until it looks like the sample texture. DOI not confirmed in search (from memory: 10.1145/218380.218446). An ICIP 1995 version also exists. — [SIGGRAPH History Archives](https://history.siggraph.org/?p=118739); [dblp record](https://dblp.org/rec/conf/siggraph/HeegerB95)
- Pre-history: A. Michael Noll's "Gaussian-Quadratic" (Bell Labs, 1962–63; documented in the technical memorandum "Patterns by 7090", 28 Aug 1962) plots points whose horizontal coordinates come from a pseudo-random Gaussian subroutine and vertical ones from a quadratic. **[TR / artwork]** — [History of Information](https://historyofinformation.com/detail.php?entryid=4438); [V&A](https://collections.vam.ac.uk/item/O1193785/gaussian-quadratic-photograph-a-michael-noll)
- Noll's memoir records Bela Julesz generating random-dot stereograms by computer and plotter at Bell Labs in the early 1960s. — [Noll 1994, "The Beginnings of Computer Art in the United States: A Memoir"](https://Monoskop.org/images/5/58/Noll_A_Michael_1994_The_Beginnings_of_Computer_Art_in_the_United_States_A_Memoir.pdf)

### Inferences
- Perlin 1985 matters for the seed theme because its Noise() is a *deterministic function of position* built from a pseudo-random table: the same point always returns the same value, so a texture is reproducible without storing it. This is background knowledge; the search summaries did not quote the paper on this point.
- Worley's "no precomputation or table storage" likewise implies feature points are regenerated on demand by hashing/seeding per cell, i.e. seed-indexed content. Inferred, not quoted.
- Reaction-diffusion textures typically start from a random initial concentration field, so the seed selects one pattern from a family; Turk's and Witkin–Kass's summaries above do not state this explicitly.
- Heeger & Bergen and Cross & Jain are "noise in, texture out" methods where a different noise seed gives a different sample of the same texture class, which is the statistical counterpart of procedural noise.

### Gaps
- Julesz's own papers (1960 Bell System Technical Journal random-dot stereograms; 1962 "Visual pattern discrimination", IRE Trans. Information Theory) were not confirmed by any search result this session; only Noll's passing mention was. Do not cite details without checking.
- Gagalowicz & Ma (1985) texture synthesis, Georg Nees "Schotter", Noll's 1966 "Human or machine" paper: searched, nothing returned; unverified.
- DOIs for Cook 1984, Gardner 1984, Turk 1991, Witkin & Kass 1991, Heeger & Bergen 1995.

## 3. Stochastic shape, plant and particle generation

### Takeaway
Reeves 1983 made stochastic processes the explicit modelling primitive; the plant-modelling papers of 1984–1990 add randomness to rule systems so that one rule set yields many distinct individuals. All items below are confirmed to exist.

### Cited Findings
- **Stiny, G. & Gips, J. (1972). "Shape grammars and the generative specification of painting and sculpture." In Information Processing 71 (Proc. IFIP Congress 1971), North-Holland, pp. 1460–1465. [PR]** First publication on shape grammars; defines a generative specification as a pair (shape specification, material specification). Congress 1971, proceedings volume dated 1972. — [Wikipedia: George Stiny](https://en.wikipedia.org/wiki/George_Stiny); [Nexus Network Journal article](https://link.springer.com/article/10.1007/s00004-015-0267-3)
- **Reeves, W. T. (1983). "Particle systems—a technique for modeling a class of fuzzy objects." ACM Transactions on Graphics 2(2): 91–108. doi:10.1145/357318.357320. [PR]** — [SIGGRAPH History Archives](https://history.siggraph.org/?p=106060); PDF at [Princeton](https://www.cs.princeton.edu/courses/archive/spr15/cos426/papers/Reeves83.pdf); [Wikipedia: Particle system](https://en.wikipedia.org/wiki/Particle_system)
- **Smith, A. R. (1984). "Plants, fractals, and formal languages." SIGGRAPH '84, Computer Graphics 18(3): 1–10. [PR]** Extends formal languages of strings to languages of labelled graphs. — [SIGGRAPH History Archives](https://history.siggraph.org/?p=107433)
- **Aono, M. & Kunii, T. L. (1984). "Botanical tree image generation." IEEE Computer Graphics and Applications 4(5): 10–34 (some sources say 10–33). doi:10.1109/MCG.1984.276141. [PR]** — reference list in [Prusinkiewicz et al.](https://www.algorithmicbotany.org/papers/developmental.sig1988.pdf)
- **Oppenheimer, P. E. (1986). "Real time design and animation of fractal plants and trees." SIGGRAPH '86, Computer Graphics 20(4): 55–64. [PR]** — same reference list, [algorithmicbotany.org](https://www.algorithmicbotany.org/papers/developmental.sig1988.pdf)
- **de Reffye, P., Edelin, C., Françon, J., Jaeger, M. & Puech, C. (1988). "Plant models faithful to botanical structure and development." SIGGRAPH '88, Computer Graphics 22(4): 151–158. [PR]** — [PDF copy](https://faculty.cc.gatech.edu/~turk/bio_sim/articles/plant_development_88.pdf); [SIGGRAPH History Archives](https://history.siggraph.org/?p=119572)
- **Prusinkiewicz, P. & Lindenmayer, A. (1990). The Algorithmic Beauty of Plants. Springer-Verlag, New York. [BOOK]** Out of print; free electronic version at algorithmicbotany.org. L-systems themselves date from Lindenmayer 1968. — [Wikipedia](https://en.wikipedia.org/wiki/The_Algorithmic_Beauty_of_Plants); [full PDF](https://algorithmicbotany.org/papers/abop/abop.pdf)
- A later descendant, Weber & Penn's tree model (SIGGRAPH '95, "Creation and rendering of realistic trees"), turned up in the same results. — [PDF](https://courses.cs.duke.edu/fall02/cps124/resources/p119-weber.pdf)

### Inferences
- From background knowledge, not confirmed this session: Reeves's paper specifies each particle attribute as mean + Rand()·variance, which is the canonical "controlled stochastic parameter" formulation; ABOP section 1.7 introduces stochastic L-systems (productions with probabilities) precisely so that the same grammar yields different specimens; de Reffye et al. drive bud death/branching with probabilities; Oppenheimer adds random variation to branching parameters. The search explicitly could not confirm the ABOP stochastic-L-system coverage, so verify in the free PDF.
- Stiny & Gips is rule-based rather than random; it belongs here as the grammar ancestor that later stochastic grammars randomised.

### Gaps
- No summary in this session quoted any of these papers on reseeding/reproducibility. Whether Reeves or ABOP say explicitly that a fixed seed reproduces the same model is unverified.
- DOIs for Smith 1984, Oppenheimer 1986, de Reffye et al. 1988 not confirmed.

## 4. Evolutionary / parameter-space image generation (genotype or seed → image)

### Takeaway
Dawkins 1986 → Sims 1991 / Todd & Latham 1992 → Bauer's Random Art (1998) is a clean progression from "a few genes determine a drawing" to "an arbitrary string seeds a random expression tree that is the picture". Bauer's site states the same-seed-same-image property in so many words.

### Cited Findings
- **Dawkins, R. (1986). The Blind Watchmaker. [BOOK + accompanying program = GAME/software]** Biomorphs are branching-tree drawings whose details are set by nine "genes"; the user repeatedly picks one of nine variants and nine new random mutants are generated. A program of the same name was sold separately as a teaching aid. — [Wikipedia: The Blind Watchmaker](https://en.wikipedia.com/wiki/The_Blind_Watchmaker); [Bullock 2006](https://eprints.soton.ac.uk/261449/1/Bullock_2006_-_Dawkins.pdf)
- Dawkins presented the biomorph program at the first Artificial Life workshop as a tool for exploring "evolvability", and later extended the genome from nine to sixteen genes. — [Bullock 2006](https://eprints.soton.ac.uk/261449/1/Bullock_2006_-_Dawkins.pdf); [Dawkins on Watchmaker Suite](https://watchmakersuite.sourceforge.net/thisismyvisionoflife.html)
- **Sims, K. (1991). "Artificial evolution for computer graphics." SIGGRAPH '91, Computer Graphics 25(4): 319–328. doi:10.1145/127719.122752. [PR]** (Thinking Machines Corp.) — [author PDF](https://www.karlsims.com/papers/SimsSiggraph91.pdf); [SIGGRAPH History Archives](https://history.siggraph.org/?p=120601)
- **Todd, S. & Latham, W. (1992). Evolutionary Art and Computers. Academic Press. ISBN 9780124371859. [BOOK]** From their work at the IBM UK Scientific Centre, Winchester; describes the Mutator system (forms given "genetic" parameters), which grew out of FormGrow/FormSynth. Called "the first [book] on this topic and a key text" by the BCS. — [Blackwell's listing](https://blackwells.co.uk/bookshop/product/Evolutionary-Art-and-Computers-by-Stephen-Todd-W-Latham/9780124371859); [BCS](https://www.bcs.org/articles-opinion-and-research/computer-art-image-of-the-month-november-2013/); [Wikipedia: William Latham](https://en.wikipedia.org/wiki/William_Latham_(computer_scientist))
- **Bauer, A. (1998). Random Art (random-art.org). [WEB / software]** "The program accepts the name of a picture and uses it as a seed from which a picture is generated randomly. The same name always yields the same picture." The pseudo-random numbers build a mathematical formula that is then evaluated per pixel. — site text as quoted on [CMU course page](https://courses.ideate.cmu.edu/15-104/f2022/index.html%3Fp=74259.html); author's posts at [math.andrej.com](https://math.andrej.com/2010/04/21/random-art-in-python/)
- Random Art is "based on an idea of genetic art by Michael Witbrock and John Mount"; the basic idea is to use a binary string as the seed of a random number generator; cited as [Bau98]. — [Dhamija & Perrig, "Déjà Vu", USENIX Security 2000](https://static.usenix.org/events/sec00/full_papers/dhamija/dhamija_html/node23.html)
- Its use for security (hash visualisation) was introduced by Adrian Perrig and Dawn Song. — [16bpp.net, "How Random Art Works"](https://16bpp.net/page/how-random-art-works)

### Inferences
- Sims's images are, from background knowledge, symbolic expressions over pixel coordinates (including noise functions) mutated at random and selected by the user; the genotype (expression) fully determines the image. Not quoted from the paper this session.
- Random Art is the bridge from this lineage to hash/identicon-style visualisation (Perrig & Song 1999 "Hash Visualization"), which another researcher's scope probably covers.

### Gaps
- Dawkins's 1989 paper "The evolution of evolvability" (in Langton, ed., Artificial Life, Addison-Wesley): exact bibliographic details were not confirmed by search; only Bullock's description of the talk was.
- Publisher/edition of The Blind Watchmaker (1986) not confirmed in search results beyond the year.
- The 1998 date for Random Art rests on the USENIX citation, not on a statement by Bauer.
- Witbrock & Mount's "genetic art" project: no primary source found.

## 5. Seed-based determinism as an explicit idea (games and software as primary sources)

### Takeaway
The explicit "a small number indexes a huge reproducible world" idea is documented most clearly in games, not papers: Akalabeth's "lucky number" (1979–80), Pitfall!'s 8-bit LFSR (1982), River Raid's hard-coded LFSR (1982), Elite's three 16-bit seeds (1984) and The Sentinel's landscape number (1986). The best documentation is, however, modern reverse-engineering, not period publications.

### Cited Findings
- **Beneath Apple Manor (Don Worth, Apple II, 1978). [GAME]** One of the first video games to use procedural generation; predates Rogue by two years, and the author says neither party knew of the other. — [Wikipedia](https://en.wikipedia.org/wiki/Beneath_Apple_Manor)
- **Akalabeth: World of Doom (Richard Garriott, written 1979, wide release by California Pacific 1980). [GAME]** The player's "lucky number" is an RNG seed: overworld, dungeon layouts and starting stats are generated from it; a blogger's mapped overworld appears "if and only if your lucky number is 1". Sources are play-through write-ups, not code analysis. — [Data Driven Gamer](https://datadrivengamer.blogspot.com/2019/01/game-39-akalabeth-world-of-doom.html); [LP write-up](https://lpix.org/sslptest/index.php?id=151314)
- **Rogue (Michael Toy, Glenn Wichman, later Ken Arnold; 1980). [GAME]** Every dungeon level and object placement is randomly generated to give a new experience each play. — [Wikipedia: Rogue](https://www.wikipedia.org/wiki/Rogue_(game)); [Game Developer, "The History of Rogue"](https://gamedeveloper.com/design/the-history-of-rogue-have-you-you-deadly-zs)
- **Pitfall! (David Crane, Activision, Atari 2600, 1982). [GAME]** No screen layouts are stored: one byte, stepped by what Crane called a "polynomial counter" (an LFSR), defines each of 255 screens in a 4 KB cartridge; the sequence is maximal-length and invertible so the player can walk left. — [evoniuk.github.io](https://evoniuk.github.io/posts/pitfall.html); [devnonsense.com](https://devnonsense.com/posts/pitfall-lfsr-math/)
- Pitfall! uses taps 3, 4, 5 and 7; only 16 of 128 possible 8-bit tap sets have period 255; the routine is about 31 bytes. — [Sam Trenholme](https://samiam.org/blog/20130608.html)
- An academic treatment of this exact technique: Ngo et al., "Entropy Lost" (PCG Workshop 2022) appeared in results (title seen only; content not read). — [pcgworkshop.com](https://www.pcgworkshop.com/archive/ngo2022entropylost.pdf)
- **River Raid (Carol Shaw, Activision, 1982). [GAME]** River width and islands come from an LFSR with a hard-coded starting value, so the river is identical every game; a 16-bit LFSR is reported for the generation. — [Wikipedia: River Raid](https://en.wikipedia.org/wiki/River_Raid); informal [1998 Usenet post](https://groups.google.com/g/rec.games.video.classic/c/WwZee3B55Rs)
- **Elite (David Braben & Ian Bell, Acornsoft, BBC Micro, 1984). [GAME]** Galaxy and system data are generated from three 16-bit seeds "twisted" with a Tribonacci-style recurrence; the next galaxy is obtained by rotating each seed byte left, cycling through 8 galaxies. — [bbcelite.com deep dive: galaxy and system seeds](https://elite.bbcelite.com/deep_dives/galaxy_and_system_seeds.html); [twisting the system seeds](https://elite.bbcelite.com/deep_dives/twisting_the_system_seeds.html); [Elite Wiki](https://wiki.alioth.net/index.php/Random_number_generator)
- Braben and Bell reportedly intended 2^48 galaxies and Acornsoft insisted on fewer to hide the mathematical origin. (The search summary rendered this as "248"; the figure comes from Wikipedia-derived text.) — [archived Wikipedia: Elite](https://webarchive.library.unt.edu/web/20161123145549/https://en.wikipedia.org/wiki/Elite_(video_game))
- Sources disagree on naming: the code annotation says Tribonacci, a Vice retrospective says the design drew on the Fibonacci sequence. — [Vice](https://www.vice.com/en/article/remembering-elite-the-most-important-game-of-the-early-80s) vs. [bbcelite.com](https://elite.bbcelite.com/deep_dives/galaxy_and_system_seeds.html)
- **The Sentinel (Geoff Crammond, Firebird, 1986). [GAME]** A pseudo-random generator (LFSR) is seeded with the landscape number so the same sequence, and therefore the same landscape, is reproduced; 1,024 seed numbers give the tile data; the level's secret code is taken from the RNG state after generation. The disassembler renamed `GetRandomNumber` to `GetNextSeedNumber` because the values are not random at all. — [thesentinel.bbcelite.com: seed number generation](https://thesentinel.bbcelite.com/deep_dives/seed_number_generation.html); [generating the landscape](https://thesentinel.bbcelite.com/deep_dives/generating_the_landscape.html); [simonowen/sentland](https://github.com/simonowen/sentland)
- Explicit statement in a web art project: Random Art, "The same name always yields the same picture" (see section 4). — [CMU course page quoting the site](https://courses.ideate.cmu.edu/15-104/f2022/index.html%3Fp=74259.html)
- Academic side: Fournier, Fussell & Carpenter state that their method "allows computing the surface to arbitrary levels of detail without increasing the database", i.e. the model is regenerated rather than stored. — [CACM](https://cacm.acm.org/research/computer-rendering-of-stochastic-models)

### Inferences
- The games converge on the same pattern independently of the SIGGRAPH literature: memory limits (4 KB cartridge, 32 KB micro) forced "store the generator and a seed, not the content". The academic papers arrive at the same reproducibility requirement for a different reason (frame-to-frame and patch-to-patch consistency).
- Three distinct uses of a seed are visible: (a) fixed seed baked in, one world for everyone (Pitfall!, River Raid, Elite); (b) user-visible number that selects a world (Akalabeth lucky number, Sentinel landscape number, Random Art picture name); (c) fresh seed each run for variety (Rogue, Beneath Apple Manor).
- The 10,000-landscape figure for The Sentinel is widely repeated but the only result that stated it was a Wikipedia list entry tagged "citation needed".

### Gaps
- **David Crane's GDC 2011 "Classic Game Postmortem: Pitfall!"**: not verified against GDC Vault; the only quotes found were on a fan site that labels them paraphrased. Screen-count wording also varies (255 vs 256; Game Informer says ~250 generated then a start point hand-picked).
- No primary statement by Braben/Bell, Crammond, Shaw or Garriott on their algorithms was found; everything is community disassembly or retrospective. The Carol Shaw interview (Vintage Computing and Gaming) cited by Wikipedia was not read.
- Rogue: no source found on whether a given seed reproduces a dungeon (later roguelikes such as DCSS document seeding, but that is post-2000).
- Geoff Crammond's authorship of The Sentinel was not named in the returned results (it is common knowledge, unverified here).
- Demoscene / screensaver generators: not researched; no sources found within the tool budget.

## 6. Survey and historical entry points (later secondary sources)

### Takeaway
For the old graphics literature the best entry point is still Ebert et al. (1994; 3rd ed. 2003); for the games side, Hendrikx et al. 2013 and Shaker–Togelius–Nelson 2016. All below are post-2000 and should be labelled secondary.

### Cited Findings
- **[BOOK, in-period]** Ebert et al., Texturing and Modeling: A Procedural Approach, 1st ed. 1994 (see section 2); written by the original authors of the noise/solid-texture/fractal-terrain papers. — [book page](https://engineering.purdue.edu/~ebertd/book/book.html)
- **[2ndary]** Smelik, R. M., de Kraker, K. J., Groenewegen, S. A., Tutenel, T. & Bidarra, R. (2009). "A survey of procedural methods for terrain modelling." Proc. CASA'09 Workshop on 3D Advanced Media in Gaming and Simulation (3AMIGAS), pp. 25–34. No DOI found. — [TU Delft](https://graphics.tudelft.nl/Publications-new/2009/SDGTB09a)
- **[2ndary]** Smelik, Tutenel, Bidarra & Benes (2014). "A Survey on Procedural Modelling for Virtual Worlds." Computer Graphics Forum 33(6): 31–50. doi:10.1111/cgf.12276. (A different paper from the 2009 one.) — [EG Digital Library](https://diglib.eg.org:443/handle/10.1111/v33i6pp031-050)
- **[2ndary]** Hendrikx, M., Meijer, S., Van Der Velden, J. & Iosup, A. (2013). "Procedural content generation for games: A survey." ACM TOMM 9(1), Article 1. doi:10.1145/2422956.2422957. — [PDF](https://course.ccs.neu.edu/cs5150f13/readings/hendrikx_pcgg.pdf)
- **[2ndary]** Shaker, N., Togelius, J. & Nelson, M. J. (2016). Procedural Content Generation in Games. Springer (Computational Synthesis and Creative Systems). doi:10.1007/978-3-319-42716-4. Free online. — [pcgbook.com](https://pcgbook.com/); [Springer](https://link.springer.com/doi/10.1007/978-3-319-42716-4)
- **[2ndary]** Togelius, Yannakakis, Stanley & Browne, "Search-based procedural content generation" (survey) appeared in results. — [PDF](https://course.ccs.neu.edu/cs5150f13/readings/togelius_sbpcg.pdf)
- **[2ndary]** Reverse-engineering documentation by Mark Moxon: fully annotated source of Elite and The Sentinel with "deep dive" essays on seed handling. — [bbcelite.com](https://www.bbcelite.com/deep_dives/galaxy_and_system_seeds.html); press coverage in [The Register](https://www.theregister.com/2021/11/17/elite_annotated_source_code/)
- **[2ndary]** Craddock, D. L., chapter "Procedural Dungeons of Doom" (Rogue history; from Dungeon Hacks, CRC Press edition). — [Taylor & Francis](https://www.taylorfrancis.com/chapters/mono/10.1201/9781003196716-2/procedural-dungeons-doom-david-craddock)
- **[2ndary]** Bullock, S. (2006) on Dawkins's biomorphs and their influence on "aesthetic evolutionary algorithms". — [ePrints Soton](https://eprints.soton.ac.uk/261449/1/Bullock_2006_-_Dawkins.pdf)
- **[2ndary]** SIGGRAPH History Archives: per-paper records for nearly every SIGGRAPH item above; useful as a stable URL when the ACM DL is not reachable. — [history.siggraph.org](https://history.siggraph.org/?p=136241)

### Inferences
- No single source spans both the SIGGRAPH stochastic-modelling line and the games line; a report will have to join Ebert et al. (graphics) with Shaker et al. / Hendrikx et al. (games) itself.

### Gaps
- Author lists for Hendrikx et al. and Smelik et al. 2014 are from memory plus partial search confirmation; check before citing.
- Whether these surveys discuss seed determinism explicitly was not checked (texts not read).
- Ken Perlin's and Paul Bourke's pages and GDC Vault were not fetched.
