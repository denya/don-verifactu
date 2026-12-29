/-!
# Executable FIPS 180-4 SHA-256 for the Lean differential-testing oracle

Used ONLY by `Oracle.Main` to cross-check `verifactu-core`'s SHA-256 hashes and chain
verification on the AEAT official vectors and generated test cases.
Never imported by the proof modules (`Verifactu.*`), where the hash function `H` is
kept completely abstract.
-/

namespace Oracle.Sha256

private def kTable : Array UInt32 := #[
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
  0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
  0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
  0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
  0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
  0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
  0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2
]

private def rotr (x : UInt32) (n : UInt32) : UInt32 :=
  (x >>> n) ||| (x <<< (32 - n))

private def readBE32 (bs : ByteArray) (off : Nat) : UInt32 :=
  let b0 := bs.get! off |>.toUInt32
  let b1 := bs.get! (off + 1) |>.toUInt32
  let b2 := bs.get! (off + 2) |>.toUInt32
  let b3 := bs.get! (off + 3) |>.toUInt32
  (b0 <<< 24) ||| (b1 <<< 16) ||| (b2 <<< 8) ||| b3

private def pad (msg : ByteArray) : ByteArray := Id.run do
  let bitLen : UInt64 := msg.size.toUInt64 * 8
  let mut out := msg.push 0x80
  while out.size % 64 != 56 do
    out := out.push 0
  for i in [0:8] do
    let shift : UInt64 := (56 - i * 8).toUInt64
    out := out.push ((bitLen >>> shift) &&& 0xff).toUInt8
  return out

private def hexDigitUpper (n : UInt8) : Char :=
  let v := n.toNat
  if v < 10 then Char.ofNat (48 + v) else Char.ofNat (55 + v)

private def wordToHexUpper (w : UInt32) : String := Id.run do
  let mut cs : List Char := []
  for i in [0:8] do
    let shift : UInt32 := (28 - i * 4).toUInt32
    let nib : UInt8 := ((w >>> shift) &&& 0xf).toUInt8
    cs := cs ++ [hexDigitUpper nib]
  return String.ofList cs

/-- Compute uppercase 64-character hexadecimal SHA-256 digest of a UTF-8 string. -/
def sha256HexUpper (s : String) : String := Id.run do
  let padded := pad s.toUTF8
  let mut h0 : UInt32 := 0x6a09e667
  let mut h1 : UInt32 := 0xbb67ae85
  let mut h2 : UInt32 := 0x3c6ef372
  let mut h3 : UInt32 := 0xa54ff53a
  let mut h4 : UInt32 := 0x510e527f
  let mut h5 : UInt32 := 0x9b05688c
  let mut h6 : UInt32 := 0x1f83d9ab
  let mut h7 : UInt32 := 0x5be0cd19
  let numBlocks := padded.size / 64
  for b in [0:numBlocks] do
    let base := b * 64
    let mut w : Array UInt32 := Array.replicate 64 0
    for i in [0:16] do
      w := w.set! i (readBE32 padded (base + i * 4))
    for i in [16:64] do
      let w15 := w[i - 15]!
      let w2 := w[i - 2]!
      let s0 := (rotr w15 7) ^^^ (rotr w15 18) ^^^ (w15 >>> 3)
      let s1 := (rotr w2 17) ^^^ (rotr w2 19) ^^^ (w2 >>> 10)
      w := w.set! i (w[i - 16]! + s0 + w[i - 7]! + s1)
    let mut a := h0
    let mut b' := h1
    let mut c := h2
    let mut d := h3
    let mut e := h4
    let mut f := h5
    let mut g := h6
    let mut h := h7
    for i in [0:64] do
      let s1 := (rotr e 6) ^^^ (rotr e 11) ^^^ (rotr e 25)
      let ch := (e &&& f) ^^^ ((~~~e) &&& g)
      let temp1 := h + s1 + ch + kTable[i]! + w[i]!
      let s0 := (rotr a 2) ^^^ (rotr a 13) ^^^ (rotr a 22)
      let maj := (a &&& b') ^^^ (a &&& c) ^^^ (b' &&& c)
      let temp2 := s0 + maj
      h := g
      g := f
      f := e
      e := d + temp1
      d := c
      c := b'
      b' := a
      a := temp1 + temp2
    h0 := h0 + a
    h1 := h1 + b'
    h2 := h2 + c
    h3 := h3 + d
    h4 := h4 + e
    h5 := h5 + f
    h6 := h6 + g
    h7 := h7 + h
  return wordToHexUpper h0 ++ wordToHexUpper h1 ++ wordToHexUpper h2 ++ wordToHexUpper h3 ++
         wordToHexUpper h4 ++ wordToHexUpper h5 ++ wordToHexUpper h6 ++ wordToHexUpper h7

end Oracle.Sha256
