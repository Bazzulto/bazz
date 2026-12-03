# 17. Time

```bazz
var launch = new DateTime(2027, 3, 1, 9, 30, 0)
var left = launch.Subtract(DateTime.UtcNow)
Console.WriteLine("{left.TotalDays.Round(1)} days to go")

var watch = Stopwatch.StartNew()
var total = 0
for i in 0..1000000 { total += i }
Console.WriteLine("summed in {watch.ElapsedMilliseconds} ms")
```

A program meets time in two ways. Sometimes it needs to know **when**:
the date of an invoice, the moment a file changed. Sometimes it needs to
know **how long**: how long a loop took, how long until a launch. A
computer keeps two clocks for that, and Bazz gives you one type for each
question:

- the **wall clock** says what time it is. It can jump: someone sets it,
  or the system corrects it from the network. `DateTime.UtcNow` reads it.
- the **monotonic clock** counts time since the machine started. It never
  goes back and never jumps, but it says nothing about the date.
  `Stopwatch` reads it.

So measure with a `Stopwatch`, never by subtracting two `DateTime.UtcNow`:
if the wall clock is set back in between, the subtraction lies.

These types live in `Bazzulto`, so you use them without an `import`:

| Type | What it is |
|------|------------|
| `Duration` | a length of time, such as 90 seconds |
| `DateTime` | an instant, in UTC: `2026-12-03T14:05:09Z` |
| `DayOfWeek` | Sunday to Saturday |
| `Timezone` | the rules of a place's clock: its offset from UTC, and its daylight saving time |
| `DateTimeLocal` | an instant as the clocks of one time zone show it |
| `Stopwatch` | measures how long something takes |

The names and the shape follow the `Bazzulto.System` crate of the Bazzulto
Standard Library (BSL): its `Duration`, `DateTime`, `DateTimeLocal`,
`Timezone` and `Stopwatch`, written the .NET way.

Not implemented yet: none of these types exists in the compiler today.

## Duration

```bazz
var lap = Duration.FromSeconds(90)
Console.WriteLine(lap)                // 00:01:30
Console.WriteLine(lap.TotalMinutes)   // 1.5
```

A length of time, counted in **nanoseconds**, billionths of a second. It
is a struct: two Durations are equal when they are equally long. It can
be negative, as the time from a later instant to an earlier one is, and
it holds any whole number of nanoseconds that fits in an Int: about 292
years either way.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Duration.Zero` | `static Zero Duration` | no time at all |
| `Duration.FromDays` | `static FromDays(days: Int) Duration` | that many days of 24 hours |
| `Duration.FromHours` | `static FromHours(hours: Int) Duration` | that many hours |
| `Duration.FromMinutes` | `static FromMinutes(minutes: Int) Duration` | that many minutes |
| `Duration.FromSeconds` | `static FromSeconds(seconds: Int) Duration` | that many seconds |
| `Duration.FromMilliseconds` | `static FromMilliseconds(milliseconds: Int) Duration` | that many thousandths of a second |
| `Duration.FromNanoseconds` | `static FromNanoseconds(nanoseconds: Int) Duration` | that many billionths of a second |
| `TotalNanoseconds` | `TotalNanoseconds Int` | the whole length, in nanoseconds |
| `TotalMilliseconds` | `TotalMilliseconds Float` | the length in milliseconds, with its fraction |
| `TotalSeconds` | `TotalSeconds Float` | the length in seconds, with its fraction |
| `TotalMinutes` | `TotalMinutes Float` | the length in minutes, with its fraction |
| `TotalHours` | `TotalHours Float` | the length in hours, with its fraction |
| `TotalDays` | `TotalDays Float` | the length in days of 24 hours, with its fraction |
| `Add` | `Add(other: Duration) Duration` | the two lengths together |
| `Subtract` | `Subtract(other: Duration) Duration` | this length minus `other` |
| `Negate` | `Negate() Duration` | the same length, with the other sign |
| `CompareTo` | `CompareTo(other: Duration) Int` | below `0` when this one is shorter, `0` when they are equal, above `0` when it is longer |

A Duration that would not fit throws an `OverflowError`, from the `From`
functions, `Add`, `Subtract` and `Negate`. Bazz has no operator
overloading, so you add two Durations with `Add`, not `+`, and compare
them with `CompareTo`: `a.CompareTo(b) < 0` reads "a is shorter than b".

Shown as text, a Duration is its hours, minutes and seconds, two digits
each: `00:01:30`. When it holds whole days, they come first, with a `.`:
`1.02:00:00` is a day and two hours. When it holds a fraction of a
second, the fraction follows, with its zeros at the end left out:
`00:00:01.5`. A negative Duration starts with `-`: `-00:00:05`.

Why "Duration" and not .NET's "TimeSpan"? It is the BSL's name, and it
says what the value is. And why signed, when the BSL's `Duration` is not?
Because the time from now to a date in the past is negative, and a
Duration that stopped at zero there would hide a mistake instead of
showing it.

## DateTime

```bazz
var moon = new DateTime(1969, 7, 20, 20, 17, 40)
Console.WriteLine(moon)                // 1969-07-20T20:17:40Z
Console.WriteLine(moon.DayOfWeek)      // Sunday
Console.WriteLine(moon.AddYears(50))   // 2019-07-20T20:17:40Z
```

An instant: one moment, the same for everyone on Earth. A DateTime is
always in **UTC**, Coordinated Universal Time, the time at longitude 0
without daylight saving. Its `Year`, `Hour` and the others are the UTC
calendar and clock. To show it as the clocks of a place show it, turn it
into a [DateTimeLocal](#datetimelocal).

Why only UTC? .NET's `DateTime` can be UTC, local or "unspecified", and a
value does not tell you which: comparing a local one with a UTC one is a
classic bug. A Bazz DateTime has one meaning. The place is a separate
type.

It is a struct: two DateTimes are equal when they are the same instant.

### The calendar

- The calendar is the **Gregorian** calendar, also before 1582, when it
  was adopted: every year has the leap days of today's rule.
- A DateTime goes from `0001-01-01T00:00:00Z` to
  `9999-12-31T23:59:59.999999999Z`, to the nanosecond. A result outside
  that range throws an `OverflowError`.
- There are **no leap seconds**: every minute has 60 seconds and every
  day 86400, as Unix time counts them. The system's clock absorbs a leap
  second by itself.

### Members

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new DateTime(year: Int, month: Int, day: Int)` | midnight UTC at the start of that day |
| constructor | `new DateTime(year: Int, month: Int, day: Int, hour: Int, minute: Int, second: Int)` | that instant, UTC; throws an `ArgumentError` when a field is outside its range, such as month `13` or February `30` |
| `DateTime.UtcNow` | `static UtcNow DateTime` | the current instant, from the wall clock |
| `DateTime.UnixEpoch` | `static UnixEpoch DateTime` | `1970-01-01T00:00:00Z`, where Unix time starts |
| `DateTime.FromUnixSeconds` | `static FromUnixSeconds(seconds: Int) DateTime` | the instant that many seconds after the Unix epoch, or before it when negative |
| `DateTime.FromUnixMilliseconds` | `static FromUnixMilliseconds(milliseconds: Int) DateTime` | the same, in milliseconds |
| `DateTime.Parse` | `static Parse(text: String) DateTime throws` | reads a DateTime from text ([below](#reading-and-writing-a-datetime)) |
| `DateTime.IsLeapYear` | `static IsLeapYear(year: Int) Bool` | whether the year has a February 29 |
| `DateTime.DaysInMonth` | `static DaysInMonth(year: Int, month: Int) Int` | `28` to `31` |
| `Year` | `Year Int` | `1` to `9999` |
| `Month` | `Month Int` | `1` (January) to `12` |
| `Day` | `Day Int` | `1` to `31` |
| `Hour` | `Hour Int` | `0` to `23` |
| `Minute` | `Minute Int` | `0` to `59` |
| `Second` | `Second Int` | `0` to `59` |
| `Millisecond` | `Millisecond Int` | `0` to `999`, the thousandths of the second |
| `Nanosecond` | `Nanosecond Int` | `0` to `999999999`, the billionths of the second |
| `DayOfWeek` | `DayOfWeek DayOfWeek` | the day of the week |
| `DayOfYear` | `DayOfYear Int` | `1` to `366` |
| `Add` | `Add(duration: Duration) DateTime` | the instant that much later, or earlier when negative |
| `AddSeconds`, `AddMinutes`, `AddHours`, `AddDays` | `AddDays(days: Int) DateTime`, and the same for the others | the instant that many units later, or earlier when negative |
| `AddMonths` | `AddMonths(months: Int) DateTime` | the same day that many months later; a day the month does not have becomes its last day |
| `AddYears` | `AddYears(years: Int) DateTime` | `AddMonths(years * 12)`, so February 29 becomes February 28 in a year that has none |
| `Subtract` | `Subtract(other: DateTime) Duration` | the time from `other` to this instant; negative when `other` is later |
| `Subtract` | `Subtract(duration: Duration) DateTime` | the instant that much earlier |
| `CompareTo` | `CompareTo(other: DateTime) Int` | below `0` when this one is earlier, `0` when they are the same instant, above `0` when it is later |
| `ToUnixSeconds` | `ToUnixSeconds() Int` | the whole seconds since the Unix epoch, rounded down |
| `ToUnixMilliseconds` | `ToUnixMilliseconds() Int` | the whole milliseconds since the Unix epoch, rounded down |
| `ToLocal` | `ToLocal() DateTimeLocal` | this instant in the local time zone, `Timezone.Local` |
| `ToLocal` | `ToLocal(zone: Timezone) DateTimeLocal` | this instant in `zone` |
| `Format` | `Format(pattern: String) String` | the instant written with a pattern ([below](#patterns)) |

`AddMonths(1)` on January 31 gives February 28, or 29 in a leap year:
the month moves first, then the day is kept inside it, as in .NET and the
BSL. `AddDays` counts days of 24 hours: in UTC there is no daylight
saving, so every day has them.

`FromUnixSeconds` and `FromUnixMilliseconds` of a number outside the
range of a DateTime throw a `ConversionError`, as converting any value
that does not fit its target does.

A DateTime is an `IParsable<DateTime>` ([chapter 13](13-the-bazzulto-namespace.md#reading-a-value-from-text-iparsablet)).

Why no `DateTime.Now`? In .NET it is the local time, and in the BSL it is
UTC. Whatever Bazz chose, half of the people who type it would get what
they did not expect. `DateTime.UtcNow` and `DateTimeLocal.Now` say which
one they give.

### DayOfWeek

```bazz
enum DayOfWeek { Sunday, Monday, Tuesday, Wednesday, Thursday, Friday, Saturday }
```

A closed enum ([chapter 13](13-the-bazzulto-namespace.md#open-and-closed-enums)):
a week has seven days, by definition, so a `switch` with an arm for each
is complete. `Sunday` is `0` and `Saturday` is `6`, as in .NET and the
BSL.

### Reading and writing a DateTime

Shown as text, a DateTime follows ISO 8601: the date, a `T`, the time,
and `Z` for UTC, as in `2026-12-03T14:05:09Z`. When the instant has a
fraction of a second, it follows the seconds, with its zeros at the end
left out: `2026-12-03T14:05:09.25Z`.

`DateTime.Parse` reads that text back, and a little more:

- a date alone, `2026-12-03`: midnight UTC;
- a date, a `T` or a space, and a time, `2026-12-03 14:05:09`, with an
  optional fraction of one to nine digits: `14:05:09.25`;
- after the time, an optional zone: `Z` for UTC, or an offset from UTC,
  `+01:00` or `-05:00`, which `Parse` takes away to give the instant in
  UTC. With no zone, the time is UTC.

Every number has exactly its digits: four for the year, two for the
others. Nothing else is read: no spaces around the text, no names of
months. As for the other `Parse` methods, a text of another form throws a
`FormatError`, `"3/12/2026" is not a DateTime`; a text of the right form
for an instant that does not exist, such as `2026-02-30` or a time of
`24:00:00`, throws a `ConversionError`, `"2026-02-30" does not fit in a
DateTime`. `ToString` and `Parse` agree: `DateTime.Parse(d.ToString())`
is `d`.

### Patterns

`Format` writes an instant with a **pattern**: text in which each `%` and
the letter after it, a **directive**, is replaced by a part of the
instant. The directives are those of C's `strftime`, which the BSL uses:

| Directive | What it writes | Example |
|-----------|----------------|---------|
| `%Y` | the year, four digits | `2026` |
| `%y` | the year in its century, two digits | `26` |
| `%m` | the month, two digits | `12` |
| `%d` | the day, two digits | `03` |
| `%H` | the hour, `00` to `23` | `14` |
| `%M` | the minute, two digits | `05` |
| `%S` | the second, two digits | `09` |
| `%f` | the microseconds, six digits | `250000` |
| `%j` | the day of the year, three digits | `337` |
| `%A` | the day of the week | `Thursday` |
| `%a` | the day of the week, three letters | `Thu` |
| `%B` | the month | `December` |
| `%b`, `%h` | the month, three letters | `Dec` |
| `%Z` | the abbreviation of the time zone | `UTC` |
| `%z` | the offset from UTC, `+hhmm` or `-hhmm` | `+0000` |
| `%n` | a line break | |
| `%t` | a tab | |
| `%%` | a `%` | `%` |

```bazz
Console.WriteLine(DateTime.UtcNow.Format("%A %d %B %Y, %H:%M"))
// Thursday 03 December 2026, 14:05
```

The names of days and months are in English, on every machine: Bazz has
one culture ([chapter 12](12-roadmap.md#more-of-the-library)).
A `%` followed by any other character, or at the very end of the pattern,
is a mistake in the pattern, and throws a `FormatError`, as a template
with a wrong brace does ([chapter 5](05-statements-and-expressions.md#formatting)).

## Time zones

```bazz
var now = DateTime.UtcNow
var tokyo = try Timezone.FindById("Asia/Tokyo")
Console.WriteLine(now.ToLocal())                        // 2026-12-03T15:05:09+01:00
Console.WriteLine(now.ToLocal(tokyo.OrElse(Timezone.Utc)))   // 2026-12-03T23:05:09+09:00
```

A **time zone** is the set of rules a place's clocks follow: how far they
are from UTC, its **offset**, and when that changes for daylight saving
time. The rules come from the IANA time zone database, which names zones
after a city, such as `Europe/Madrid`, and which every Unix system
installs as a folder of files, one per zone, in the TZif format (RFC 8536).

### Timezone

A class of `Bazzulto`.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `Timezone.Utc` | `static Utc Timezone` | UTC: offset zero, no daylight saving, abbreviation `UTC` |
| `Timezone.Local` | `static Local Timezone` | the zone of the machine ([below](#the-local-time-zone)) |
| `Timezone.FindById` | `static FindById(id: String) Timezone throws` | the zone named `id`: a name of the IANA database, such as `"America/New_York"`, a POSIX rule, such as `"EST5EDT,M3.2.0,M11.1.0"`, or `"UTC"`; throws a `NotFoundError` when there is none |
| `OffsetAt` | `OffsetAt(instant: DateTime) Duration` | how far the zone's clocks are ahead of UTC at that instant; negative west of Greenwich |
| `AbbreviationAt` | `AbbreviationAt(instant: DateTime) String` | the zone's abbreviation at that instant, such as `"CET"` or `"CEST"` |
| `IsDaylightSavingAt` | `IsDaylightSavingAt(instant: DateTime) Bool` | whether daylight saving time is in effect then |

The rules of a zone change with the instant, so every question takes one:
Madrid is one hour ahead of UTC in January and two in July.

The IANA files are where the system keeps them: `/system/share/zoneinfo`
on Bazzulto, `/usr/share/zoneinfo` on other systems. A machine without
them still has `UTC` and every POSIX rule.

### The local time zone

`Timezone.Local` is the zone the machine is set to, found the way the BSL,
Linux and macOS find it:

```mermaid
flowchart TD
    A{"is TZ set?"} -->|"yes, empty, UTC or UTC0"| U["UTC"]
    A -->|"yes, any other value"| F{"FindById(TZ) finds a zone?"}
    F -->|yes| Z["that zone"]
    F -->|no| L
    A -->|no| L{"/etc/localtime is a TZif file?"}
    L -->|yes| T["the zone of that file"]
    L -->|no| U
```

`TZ` is the environment variable ([chapter 16](16-files-and-the-environment.md#environment-variables)),
and a `:` at its start is skipped, as POSIX allows. Reading
`Timezone.Local` never fails: when nothing tells the zone, it is UTC. It
looks again each time you read it, so a program that sets `TZ` with
`Environment.SetVariable` sees the new zone from then on.

### DateTimeLocal

An instant together with a time zone: what a clock on the wall of that
place shows. A DateTime's `ToLocal` makes one.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `DateTimeLocal.Now` | `static Now DateTimeLocal` | the current instant in `Timezone.Local` |
| `Utc` | `Utc DateTime` | the instant itself |
| `Zone` | `Zone Timezone` | the time zone |
| `Offset` | `Offset Duration` | how far the zone is ahead of UTC at this instant |
| `Abbreviation` | `Abbreviation String` | the zone's abbreviation at this instant, such as `"CET"` |
| `IsDaylightSaving` | `IsDaylightSaving Bool` | whether daylight saving time is in effect at this instant |
| `Year` ... `Nanosecond`, `DayOfWeek`, `DayOfYear` | as on a DateTime | the calendar and the clock of the place |
| `Format` | `Format(pattern: String) String` | as on a DateTime, with the place's clock; `%Z` and `%z` write its abbreviation and offset |

Shown as text, a DateTimeLocal is the local date and time, then the
offset instead of the `Z`: `2026-12-03T15:05:09+01:00`.
`DateTime.Parse` reads that text back as the same instant.

It is a struct: two DateTimeLocals are equal when their instants are
equal and their zones are the same `Timezone` object. To do arithmetic, take the `Utc` instant, add to
it, and make a new DateTimeLocal with `ToLocal(zone)`: the place's offset
may be different at the new instant.

## Stopwatch

```bazz
var watch = Stopwatch.StartNew()
Work()
watch.Stop()
Console.WriteLine("took {watch.Elapsed}")   // took 00:00:00.0153
```

Measures how long something takes, on the monotonic clock. It is running
or stopped, and adds up the time it ran:

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new Stopwatch()` | a stopped Stopwatch that has measured nothing |
| `Stopwatch.StartNew` | `static StartNew() Stopwatch` | a new Stopwatch, already running |
| `Start` | `Start()` | starts or goes on measuring; nothing when it is running |
| `Stop` | `Stop()` | stops measuring and keeps what it measured; nothing when it is stopped |
| `Reset` | `Reset()` | stops, and forgets what it measured |
| `Restart` | `Restart()` | forgets what it measured, and starts again |
| `IsRunning` | `IsRunning Bool` | whether it is measuring |
| `Elapsed` | `Elapsed Duration` | the time measured so far, including the current run when it is running |
| `ElapsedMilliseconds` | `ElapsedMilliseconds Int` | `Elapsed` in whole milliseconds |

A Stopwatch's `Elapsed` never goes down while it runs, whatever happens
to the wall clock. How fine it is depends on the machine's clock; on
Bazzulto it is the Arm Generic Timer, which ticks millions of times a
second.

## What can fail

A DateTime or a Duration outside its range, a field outside its range,
and a mistake in a pattern are mistakes the program makes, like an index
outside a List: they are not marked `throws`. Reading a DateTime from
text and finding a time zone depend on data from outside the program, so
`DateTime.Parse` and `Timezone.FindById` are marked `throws`
([chapter 10](10-exceptions.md#who-must-handle-what-can-throw)).

| Member | Class | Message |
|--------|-------|---------|
| `new DateTime(...)`, `DaysInMonth`, `IsLeapYear`, with a field outside its range | `ArgumentError` | `<field> <n> is outside <low> to <high>`, such as `month 13 is outside 1 to 12` or `day 30 is outside 1 to 28` |
| `Add` and the other arithmetic of a DateTime, outside its range | `OverflowError` | `the result does not fit in a DateTime` |
| a `From` function, `Add`, `Subtract` or `Negate` of a Duration, or `Subtract` of two DateTimes, outside the range of a Duration | `OverflowError` | `the result does not fit in a Duration` |
| `FromUnixSeconds`, `FromUnixMilliseconds`, outside the range of a DateTime | `ConversionError` | `<value> does not fit in a DateTime` |
| `DateTime.Parse` of a text of another form | `FormatError` | `<text> is not a DateTime` |
| `DateTime.Parse` of an instant that does not exist | `ConversionError` | `<text> does not fit in a DateTime` |
| `Format` with a `%` and a character that is not a directive | `FormatError` | ``the pattern has `%<c>`, which is not a directive`` |
| `Format` with a `%` at the end of the pattern | `FormatError` | ``the pattern ends with a `%` that starts no directive`` |
| `Timezone.FindById` of a zone that does not exist, or whose file cannot be read | `NotFoundError` | `no time zone is named <id>` |

`<field>` is one of `year`, `month`, `day`, `hour`, `minute` and
`second`, and `<low>` and `<high>` are its range: the range of `day`
depends on the month and the year. `<id>` is shown with its quotes.
