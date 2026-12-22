package nu9ve.items

import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.Locale

/** An instant of the contract: seconds since the epoch and nanoseconds. */
data class ItemInstant(val seconds: Long, val nanos: Int) : Comparable<ItemInstant> {
    override fun compareTo(other: ItemInstant): Int = compareValuesBy(this, other, { it.seconds }, { it.nanos })
}

private val SHAPE = Regex("([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})(?:\\.([0-9]{1,9}))?Z")

internal fun parseInstant(value: String): ItemInstant? {
    val parts = SHAPE.matchEntire(value)?.groupValues ?: return null
    val (year, month, day) = parts.subList(1, 4).map { it.toLong() }
    val (hour, minute, second) = parts.subList(4, 7).map { it.toLong() }
    val leap = year % 4 == 0L && (year % 100 != 0L || year % 400 == 0L)
    val days = when (month) {
        1L, 3L, 5L, 7L, 8L, 10L, 12L -> 31
        4L, 6L, 9L, 11L -> 30
        2L -> if (leap) 29 else 28
        else -> return null
    }
    if (day !in 1..days || hour > 23 || minute > 59 || second > 59) return null
    val nanos = parts[7].padEnd(9, '0').toInt()
    return ItemInstant(daysFromCivil(year, month, day) * 86400 + hour * 3600 + minute * 60 + second, nanos)
}

/** Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm). */
private fun daysFromCivil(year: Long, month: Long, day: Long): Long {
    val y = if (month <= 2) year - 1 else year
    val era = (if (y >= 0) y else y - 399) / 400
    val yearOfEra = y - era * 400
    val dayOfYear = (153 * (month + (if (month > 2) -3 else 9)) + 2) / 5 + day - 1
    val dayOfEra = yearOfEra * 365 + yearOfEra / 4 - yearOfEra / 100 + dayOfYear
    return era * 146097 + dayOfEra - 719468
}

private val WRITTEN = DateTimeFormatter.ofPattern("uuuu-MM-dd'T'HH:mm:ss.SSS'Z'", Locale.ROOT).withZone(ZoneOffset.UTC)

/** Now as RFC 3339 in UTC with milliseconds, as §2 writes it. */
internal fun now(): String = WRITTEN.format(Instant.now())
