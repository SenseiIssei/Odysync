/**
 * What the browser engine of the window leaves out. It offers these languages,
 * but writes their dates as "2026 M10 5" and "yesterday" in English, and has
 * nothing at all in Georgian, which then comes out in the language of Windows.
 *
 * The words are those of the Unicode language data. A test compares them with
 * it, as Node brings all of it along.
 */
export interface OwnWords {
  /** January to December, as they are written in a date. */
  months: string;
  /** A date of `{d}`, `{m}` and `{y}`. */
  date: string;
  today: string;
  yesterday: string;
  daysAgo: string;
  /** Before the last of a list; left out where the engine knows it. */
  and?: string;
  /** Left out where the engine writes numbers the right way. */
  numbers?: {
    /** A language that writes its numbers and the time of day the same way. */
    like: string;
    /** Byte to terabyte, the large ones as the texts write them. */
    sizes: string[];
    second: string;
  };
}

export const OWN_WORDS: Record<string, OwnWords> = {
  pa: {
    months: "ਜਨ ਫ਼ਰ ਮਾਰਚ ਅਪ੍ਰੈ ਮਈ ਜੂਨ ਜੁਲਾ ਅਗ ਸਤੰ ਅਕਤੂ ਨਵੰ ਦਸੰ",
    date: "{d} {m} {y}",
    today: "ਅੱਜ",
    yesterday: "ਬੀਤਿਆ ਕੱਲ੍ਹ",
    daysAgo: "{n} ਦਿਨ ਪਹਿਲਾਂ",
    and: "ਅਤੇ",
  },
  kk: {
    months: "қаң. ақп. нау. сәу. мам. мау. шіл. там. қыр. қаз. қар. жел.",
    date: "{y} ж. {d} {m}",
    today: "бүгін",
    yesterday: "кеше",
    daysAgo: "{n} күн бұрын",
    numbers: { like: "uk", sizes: ["байт", "KB", "MB", "GB", "TB"], second: "с" },
  },
  az: {
    months: "yan fev mar apr may iyn iyl avq sen okt noy dek",
    date: "{d} {m} {y}",
    today: "bu gün",
    yesterday: "dünən",
    daysAgo: "{n} gün öncə",
    and: "və",
    numbers: { like: "de", sizes: ["bayt", "KB", "MB", "GB", "TB"], second: "san" },
  },
  ka: {
    months: "იან. თებ. მარ. აპრ. მაი. ივნ. ივლ. აგვ. სექ. ოქტ. ნოე. დეკ.",
    date: "{d} {m} {y}",
    today: "დღეს",
    yesterday: "გუშინ",
    daysAgo: "{n} დღის წინ",
    and: "და",
    numbers: { like: "uk", sizes: ["ბაიტი", "KB", "MB", "GB", "TB"], second: "წმ" },
  },
};
