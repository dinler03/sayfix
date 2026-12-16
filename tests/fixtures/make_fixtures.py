#!/usr/bin/env python3
"""Creates the sample documents in this folder. Needs Python 3 and OpenSSL 3.4
or newer (for the signed files); no other packages.

Run it from anywhere: python3 tests/fixtures/make_fixtures.py
Keys are made anew on every run and thrown away, so the signed files and
signature-root.der always change together."""
import hashlib, math, os, pathlib, subprocess, tempfile, zipfile, zlib

HERE = pathlib.Path(__file__).resolve().parent
PASSWORD = b"sayfix-test"


# ---------------------------------------------------------------- PDF writing
class Pdf:
    """Writes objects in order with a classic cross-reference table."""

    def __init__(self):
        self.objects = []

    def add(self, body):
        self.objects.append(body if isinstance(body, bytes) else body.encode("cp1252"))
        return len(self.objects)

    def stream(self, data, extra="", compress=True):
        if isinstance(data, str):
            data = data.encode("cp1252")
        if compress:
            data = zlib.compress(data, 9)
            extra += " /Filter /FlateDecode"
        return self.add(f"<<{extra} /Length {len(data)} >>\nstream\n".encode() + data + b"\nendstream")

    def save(self, root, trailer=""):
        out = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
        offsets = []
        for number, body in enumerate(self.objects, 1):
            offsets.append(len(out))
            out += f"{number} 0 obj\n".encode() + body + b"\nendobj\n"
        start = len(out)
        out += f"xref\n0 {len(offsets) + 1}\n0000000000 65535 f \n".encode()
        out += b"".join(f"{o:010} 00000 n \n".encode() for o in offsets)
        out += f"trailer\n<< /Size {len(offsets) + 1} /Root {root} 0 R {trailer} >>\nstartxref\n{start}\n%%EOF\n".encode()
        return bytes(out)


def escape(text):
    return text.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")


def text(x, y, size, value, font="F1"):
    return f"BT /{font} {size} Tf {x} {y} Td ({escape(value)}) Tj ET\n"


def paged(contents, size=(595, 842), resources="", compress=True):
    """A document with one content stream per page. Returns (pdf, root, page ids)."""
    pdf = Pdf()
    regular = pdf.add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")
    bold = pdf.add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>")
    tree = len(pdf.objects) + 2 * len(contents) + 1
    pages = []
    for content in contents:
        stream = pdf.stream(content, compress=compress)
        pages.append(pdf.add(
            f"<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 {size[0]} {size[1]}] /Contents {stream} 0 R "
            f"/Resources << /Font << /F1 {regular} 0 R /F2 {bold} 0 R >> {resources} >> >>"))
    kids = " ".join(f"{p} 0 R" for p in pages)
    assert pdf.add(f"<< /Type /Pages /Kids [{kids}] /Count {len(pages)} >>") == tree
    root = pdf.add(f"<< /Type /Catalog /Pages {tree} 0 R >>")
    return pdf, root, pages


# ----------------------------------------------------------------- documents
REPORT = [
    ("Garden report", ["The tomatoes were planted in the second week of May.",
                       "Contact: Deniz Example, phone 555 0100.",
                       "Watering takes about twenty minutes in the evening."]),
    ("Harvest", ["Beans: 14 kg. Courgettes: 9 kg. Tomatoes: 31 kg.",
                 "The first frost came on 3 November."]),
    ("Next year", ["Move the herbs closer to the kitchen door.",
                   "Try a second row of beans along the fence."]),
]


def report():
    pages = []
    for title, lines in REPORT:
        body = "0.15 0.45 0.35 rg 56 770 483 4 re f 0 g\n" + text(56, 730, 26, title, "F2")
        body += "".join(text(56, 690 - 26 * i, 13, line) for i, line in enumerate(lines))
        pages.append(body)
    return paged(pages)


def book():
    places = ["harbour", "station", "library", "market", "bridge", "museum", "bakery", "lighthouse"]
    things = ["a blue bicycle", "two old maps", "a box of pears", "a brass key", "three letters"]
    pages = []
    for n in range(1, 81):
        body = text(56, 770, 20, f"Chapter {n}", "F2")
        for i in range(24):
            place, thing = places[(n + i) % 8], things[(n * 3 + i) % 5]
            body += text(56, 730 - 26 * i, 12, f"{i + 1}. On day {n}, someone left {thing} near the {place}.")
        pages.append(body)
    pdf, root, _ = paged(pages)
    return pdf.save(root)


def landscape(number, w=420, h=300):
    """A drawn sunset: sky, sun and two rows of hills; differs per page."""
    rows = bytearray()
    sun = (w * (0.15 + 0.06 * number), h * (0.30 + 0.015 * number))
    for y in range(h):
        for x in range(w):
            t = y / h
            color = [250 - 60 * t, 190 - 70 * t, 120 + 70 * t]
            d = math.hypot(x - sun[0], y - sun[1])
            if d < 34:
                color = [255, 240, 190]
            elif d < 80:
                glow = (80 - d) / 46 * 0.5
                color = [c + (255 - c) * glow for c in color]
            far = h * (0.62 + 0.07 * math.sin(x / 47 + number) + 0.03 * math.sin(x / 17))
            near = h * (0.78 + 0.06 * math.sin(x / 61 + 2 * number) + 0.02 * math.sin(x / 13))
            if y > near:
                color = [38, 70 - 20 * (y - near) / h, 62]
            elif y > far:
                color = [92, 98 + 12 * math.sin(x / 9), 120]
            grain = ((x * 7919 + y * 104729 + number * 31) % 11) - 5
            rows += bytes(max(0, min(255, int(c + grain))) for c in color)
    return bytes(rows)


def photos():
    pdf = Pdf()
    tree = 12 * 3 + 1
    pages = []
    for n in range(1, 13):
        image = pdf.stream(landscape(n), " /Type /XObject /Subtype /Image /Width 420 /Height 300 "
                                         "/ColorSpace /DeviceRGB /BitsPerComponent 8")
        content = pdf.stream("q 420 0 0 300 0 0 cm /Im Do Q")
        pages.append(pdf.add(f"<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 420 300] /Contents {content} 0 R "
                             f"/Resources << /XObject << /Im {image} 0 R >> >> >>"))
    kids = " ".join(f"{p} 0 R" for p in pages)
    assert pdf.add(f"<< /Type /Pages /Kids [{kids}] /Count 12 >>") == tree
    return pdf.save(pdf.add(f"<< /Type /Catalog /Pages {tree} 0 R >>"))


def printed_form():
    """Lines and boxes only: nothing on the page is a form field yet."""
    body = text(56, 770, 24, "Summer course registration", "F2")
    body += text(56, 725, 12, "Full name") + "1 w 150 720 m 420 720 l S\n"
    body += text(56, 690, 12, "Phone:")
    body += text(56, 650, 12, "E-mail") + "150 640 270 24 re S\n"
    body += text(56, 610, 12, "I will join") 
    for i, day in enumerate(["Monday", "Wednesday", "Friday"]):
        body += f"{150 + 100 * i} 606 14 14 re S\n" + text(170 + 100 * i, 609, 12, day)
    body += text(56, 570, 12, "Notes") + "150 480 360 100 re S\n"
    body += text(56, 425, 12, "Signature") + "150 420 m 360 420 l S\n"
    pdf, root, _ = paged([body])
    return pdf.save(root)


def fillable_form():
    pdf, root, (page,) = paged([text(56, 770, 22, "Library card", "F2") + text(56, 720, 12, "Name")
                                + text(56, 680, 12, "Send me the newsletter")])
    on = pdf.stream("0.1 0.4 0.3 rg 3 3 10 10 re f", " /Type /XObject /Subtype /Form /BBox [0 0 16 16]")
    off = pdf.stream("", " /Type /XObject /Subtype /Form /BBox [0 0 16 16]")
    name = pdf.add(f"<< /Type /Annot /Subtype /Widget /FT /Tx /T (holder) /V (Sample Reader) /DA (/F1 12 Tf 0 g) "
                   f"/Rect [200 712 440 734] /F 4 /P {page} 0 R /MK << /BC [0 0 0] >> >>")
    news = pdf.add(f"<< /Type /Annot /Subtype /Widget /FT /Btn /T (newsletter) /V /Off /AS /Off "
                   f"/Rect [200 676 216 692] /F 4 /P {page} 0 R /MK << /BC [0 0 0] >> "
                   f"/AP << /N << /Yes {on} 0 R /Off {off} 0 R >> >> >>")
    pdf.objects[page - 1] = pdf.objects[page - 1][:-2] + f"/Annots [{name} 0 R {news} 0 R] >>".encode()
    pdf.objects[root - 1] = (pdf.objects[root - 1][:-2]
                             + f"/AcroForm << /Fields [{name} 0 R {news} 0 R] /DA (/F1 12 Tf 0 g) "
                               f"/DR << /Font << /F1 1 0 R >> >> >> >>".encode())
    return pdf.save(root)


# ---------------------------------------------------------------- encryption
PADDING = bytes.fromhex("28BF4E5E4E758A4164004E56FFFA01082E2E00B6D0683E802F0CA9FE6453697A")
FILE_ID = hashlib.md5(b"sayfix fixtures").digest()
PERMISSIONS = 0xFFFFFFFC


def md5(data):
    return hashlib.md5(data).digest()


def rc4(key, data):
    box, j = list(range(256)), 0
    for i in range(256):
        j = (j + box[i] + key[i % len(key)]) % 256
        box[i], box[j] = box[j], box[i]
    out, i, j = bytearray(), 0, 0
    for byte in data:
        i = (i + 1) % 256
        j = (j + box[i]) % 256
        box[i], box[j] = box[j], box[i]
        out.append(byte ^ box[(box[i] + box[j]) % 256])
    return bytes(out)


def repeat_rc4(key, data):
    for round_ in range(20):
        data = rc4(bytes(b ^ round_ for b in key), data)
    return data


def encryption(aes):
    """Key and /Encrypt dictionary of the standard 128-bit handler (revision 3 or 4)."""
    password = (PASSWORD + PADDING)[:32]
    owner = md5((b"sayfix-owner" + PADDING)[:32])
    for _ in range(50):
        owner = md5(owner)
    o = repeat_rc4(owner, password)
    key = md5(password + o + PERMISSIONS.to_bytes(4, "little") + FILE_ID)
    for _ in range(50):
        key = md5(key)
    u = repeat_rc4(key, md5(PADDING + FILE_ID)) + bytes(16)
    common = f"/Filter /Standard /Length 128 /O <{o.hex()}> /U <{u.hex()}> /P {PERMISSIONS - 2**32}"
    if aes:
        return key, f"<< {common} /V 4 /R 4 /CF << /StdCF << /CFM /AESV2 /AuthEvent /DocOpen /Length 16 >> >> /StmF /StdCF /StrF /StdCF >>"
    return key, f"<< {common} /V 2 /R 3 >>"


def object_key(key, number, aes):
    return md5(key + number.to_bytes(3, "little") + b"\0\0" + (b"sAlT" if aes else b""))


def encrypt_streams(pdf, key, aes):
    for index, body in enumerate(pdf.objects):
        head, found, rest = body.partition(b"\nstream\n")
        if not found:
            continue
        data = rest[: -len(b"\nendstream")]
        own = object_key(key, index + 1, aes)
        if aes:
            iv = md5(b"iv%d" % index)
            data = iv + run(["openssl", "enc", "-aes-128-cbc", "-K", own.hex(), "-iv", iv.hex()], data)
        else:
            data = rc4(own, data)
        head = head[: head.rindex(b"/Length")] + f"/Length {len(data)} ".encode() + (b"/Filter /FlateDecode " if b"/Flate" in head else b"") + b">>"
        head = head.replace(b" /Filter /FlateDecode /Length", b" /Length", 1)
        pdf.objects[index] = head + b"\nstream\n" + data + b"\nendstream"


def locked(aes):
    pdf, root, _ = report()
    key, dictionary = encryption(aes)
    encrypt_streams(pdf, key, aes)
    number = pdf.add(dictionary)
    return pdf.save(root, f"/Encrypt {number} 0 R /ID [<{FILE_ID.hex()}> <{FILE_ID.hex()}>]")


# ---------------------------------------------------------------- signatures
GAP = 12000  # hex digits kept free for a signature


def run(command, data=None):
    return subprocess.run(command, input=data, capture_output=True, check=True).stdout


def certificates(folder):
    """A root and two signers (RSA and P-256), in date from 2026 to 2046."""
    def path(name):
        return str(folder / name)

    run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-sha256", "-keyout", path("root.key"),
         "-out", path("root.pem"), "-subj", "/O=Sayfix test files/CN=Sayfix Test Root",
         "-not_before", "20260101000000Z", "-not_after", "20460101000000Z"])
    for name, algorithm in [("rsa", ["rsa:2048"]), ("ec", ["ec", "-pkeyopt", "ec_paramgen_curve:P-256"])]:
        run(["openssl", "req", "-x509", "-newkey", *algorithm, "-nodes", "-sha256", "-keyout", path(f"{name}.key"),
             "-out", path(f"{name}.pem"), "-subj", f"/O=Sayfix test files/CN=Sayfix Test Signer {name.upper()}",
             "-CA", path("root.pem"), "-CAkey", path("root.key"), "-addext", "basicConstraints=critical,CA:FALSE",
             "-not_before", "20260101000000Z", "-not_after", "20460101000000Z"])
    return run(["openssl", "x509", "-in", path("root.pem"), "-outform", "DER"])


def cms(folder, data, signer="rsa", attached=False, cades=False):
    options = ["-nodetach"] if attached else []
    if cades:
        options.append("-cades")
    return run(["openssl", "cms", "-sign", "-binary", "-md", "sha256", "-outform", "DER", "-signer",
                str(folder / f"{signer}.pem"), "-inkey", str(folder / f"{signer}.key"), *options], data)


def unsigned(subfilter, key=None, contents=None):
    """A page with a signature field whose value is still empty."""
    body = "0.9 0.5 0.1 rg 40 40 120 60 re f 0 g\n" + text(40, 250, 18, "Signed agreement", "F2")
    pdf, root, (page,) = paged([body], size=(300, 300), compress=False)
    value = contents or f"<{'0' * GAP}>"
    signature = pdf.add(f"<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /{subfilter} "
                        f"/ByteRange [0 {'*' * 9} {'*' * 9} {'*' * 9}] /Contents {value} >>")
    field = pdf.add(f"<< /Type /Annot /Subtype /Widget /FT /Sig /T (approval) /Rect [0 0 0 0] /F 132 "
                    f"/P {page} 0 R /V {signature} 0 R >>")
    pdf.objects[page - 1] = pdf.objects[page - 1][:-2] + f"/Annots [{field} 0 R] >>".encode()
    pdf.objects[root - 1] = pdf.objects[root - 1][:-2] + f"/AcroForm << /Fields [{field} 0 R] /SigFlags 3 >> >>".encode()
    trailer = ""
    if key:
        encrypt_streams(pdf, key[0], False)
        trailer = f"/Encrypt {pdf.add(key[1])} 0 R /ID [<{FILE_ID.hex()}> <{FILE_ID.hex()}>]"
    return pdf.save(root, trailer)


def fill_in(data, start, end, make):
    """Sets /ByteRange around the gap start..end and writes the signature there."""
    for number in (start, end, len(data) - end):
        data = data.replace(b"*" * 9, str(number).ljust(9).encode(), 1)
    blob = make(data[:start] + data[end:]).hex().encode()
    inner = data.index(b"<" + b"0" * GAP, start - 1) + 1
    return data[:inner] + blob + data[inner + len(blob):]


def sign(data, make):
    start = data.index(b"<" + b"0" * GAP)
    return fill_in(data, start, start + GAP + 2, make)


def signed_files(folder):
    detached = lambda d: cms(folder, d)
    good = sign(unsigned("ETSI.CAdES.detached"), lambda d: cms(folder, d, cades=True))
    yield "signed.pdf", good
    yield "signed-p256.pdf", sign(unsigned("adbe.pkcs7.detached"), lambda d: cms(folder, d, "ec"))
    yield "signed-sha1.pdf", sign(unsigned("adbe.pkcs7.sha1"),
                                  lambda d: cms(folder, hashlib.sha1(d).digest(), attached=True))
    yield "signed-locked.pdf", sign(unsigned("adbe.pkcs7.detached", encryption(False)), detached)

    # Later change: a comment is appended after signing.
    start = good.rindex(b"startxref")
    old_xref = good[start:].split()[1].decode()
    size = good.count(b" 0 obj\n") + 1
    note = f"{size} 0 obj\n<< /Note (added later) >>\nendobj\n".encode()
    xref = len(good) + len(note)
    yield "signed-then-extended.pdf", good + note + (
        f"xref\n{size} 1\n{len(good):010} 00000 n \ntrailer\n<< /Size {size + 1} /Root "
        f"{root_of(good)} 0 R /Prev {old_xref} >>\nstartxref\n{xref}\n%%EOF\n").encode()

    # Attack: the gap is wider than the signature and hides another entry.
    data = unsigned("adbe.pkcs7.detached", contents=f"<{'0' * GAP}> /Reason (this part is not signed)")
    start = data.index(b"<" + b"0" * GAP)
    yield "attack-wide-gap.pdf", fill_in(data, start, data.index(b"not signed)") + 11, detached)

    # Attack: the gap is a string in a comment; the real value is elsewhere.
    real = f"<{'0' * GAP}>"
    data = unsigned("adbe.pkcs7.detached", contents=f"<00> % /Contents {real}\n")
    yield "attack-comment.pdf", sign(data, detached)

    # Attack: a new signature object copies the old signature, but the page differs.
    number = int(good[: good.index(b" 0 obj\n<< /Type /Sig ")].split()[-1])
    begin = good.index(f"{number} 0 obj\n".encode())
    body = good[begin: good.index(b"endobj", begin) + 7]
    page = good.index(b"0.9 0.5 0.1 rg")
    changed = bytearray(good)
    changed[page: page + 14] = b"0.1 0.5 0.9 rg"
    xref = len(changed) + len(body)
    yield "attack-replaced-object.pdf", bytes(changed) + body + (
        f"xref\n{number} 1\n{len(changed):010} 00000 n \ntrailer\n<< /Size {size} /Root {root_of(good)} 0 R "
        f"/Prev {old_xref} >>\nstartxref\n{xref}\n%%EOF\n").encode()


def root_of(data):
    return data[data.rindex(b"/Root") + 6:].split()[0].decode()


# -------------------------------------------------------------- office files
def package(parts):
    path = pathlib.Path(tempfile.mkstemp()[1])
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        for name, data in parts.items():
            z.writestr(zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0)), '<?xml version="1.0" encoding="UTF-8"?>' + data, zipfile.ZIP_DEFLATED)
    data = path.read_bytes()
    path.unlink()
    return data


TYPES = "http://schemas.openxmlformats.org/package/2006/content-types"
RELS = "http://schemas.openxmlformats.org/package/2006/relationships"
OFFICE = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"


def rels(*items):
    return f'<Relationships xmlns="{RELS}">' + "".join(
        f'<Relationship Id="rId{i}" Type="{OFFICE}/{kind}" Target="{target}"/>' for i, (kind, target) in enumerate(items, 1)
    ) + "</Relationships>"


def content_types(**parts):
    overrides = "".join(f'<Override PartName="/{name.replace("__", "/")}.xml" ContentType="application/vnd.openxmlformats-officedocument.{kind}+xml"/>' for name, kind in parts.items())
    return (f'<Types xmlns="{TYPES}"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
            f'<Default Extension="xml" ContentType="application/xml"/>{overrides}</Types>')


def letter():
    def p(value, style=""):
        return f'<w:p><w:r><w:rPr>{style}</w:rPr><w:t xml:space="preserve">{value}</w:t></w:r></w:p>'

    rows = "".join("<w:tr>" + "".join(f"<w:tc>{p(c)}</w:tc>" for c in row) + "</w:tr>"
                   for row in [("Gün", "Etkinlik"), ("Salı", "Çömlek atölyesi"), ("Perşembe", "Şiir gecesi")])
    body = (p("Mahalle etkinlikleri", '<w:b/><w:sz w:val="36"/>') + p("Sevgili komşular, bu ayki programımız aşağıda.")
            + f"<w:tbl>{rows}</w:tbl>" + p("Görüşmek üzere!", '<w:color w:val="2F6F5E"/>'))
    return package({
        "[Content_Types].xml": content_types(word__document="wordprocessingml.document.main"),
        "_rels/.rels": rels(("officeDocument", "word/document.xml")),
        "word/document.xml": f'<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>',
    })


def slides():
    names = (f'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{OFFICE}" '
             'xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"')

    def shape(number, x, y, w, h, value, size, fill=""):
        return (f'<p:sp><p:nvSpPr><p:cNvPr id="{number}" name="Shape {number}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>'
                f'<a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{fill}</p:spPr>'
                f'<p:txBody><a:bodyPr/><a:p><a:r><a:rPr sz="{size}"/><a:t>{value}</a:t></a:r></a:p></p:txBody></p:sp>')

    def slide(title, line):
        band = '<a:solidFill><a:srgbClr val="F2C14E"/></a:solidFill>'
        return (f"<p:sld {names}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"
                + shape(2, 600000, 500000, 11000000, 1200000, title, 4000, band) + shape(3, 600000, 2300000, 11000000, 900000, line, 2400)
                + "</p:spTree></p:cSld></p:sld>")

    return package({
        "[Content_Types].xml": content_types(ppt__presentation="presentationml.presentation.main", ppt__slides__slide1="presentationml.slide", ppt__slides__slide2="presentationml.slide"),
        "_rels/.rels": rels(("officeDocument", "ppt/presentation.xml")),
        "ppt/presentation.xml": f'<p:presentation {names}><p:sldIdLst><p:sldId id="256" r:id="rId1"/><p:sldId id="257" r:id="rId2"/></p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/></p:presentation>',
        "ppt/_rels/presentation.xml.rels": rels(("slide", "slides/slide1.xml"), ("slide", "slides/slide2.xml")),
        "ppt/slides/slide1.xml": slide("Arıcılığa giriş", "Kovan, petek ve ilk bahar bakımı"),
        "ppt/slides/slide2.xml": slide("Ne gerekir?", "Maske, körük ve sabır"),
    })


def main():
    pdf, root, _ = report()
    files = {
        "report.pdf": pdf.save(root),
        "report-locked.pdf": locked(True),
        "book-80-pages.pdf": book(),
        "photos-12-pages.pdf": photos(),
        "printed-form.pdf": printed_form(),
        "fillable-form.pdf": fillable_form(),
        "letter.docx": letter(),
        "slides.pptx": slides(),
    }
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder)
        files["signature-root.der"] = certificates(folder)
        files.update(signed_files(folder))
    for name, data in files.items():
        (HERE / name).write_bytes(data)
        print(f"{len(data):8}  {name}")


if __name__ == "__main__":
    main()
