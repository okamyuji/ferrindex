package demo

/** 注文 */
data class Order(val id: Int, var note: String = "", seed: Int) {
    val total = seed * 2

    fun add(n: Int): Order {
        val local = n + 1
        fun inner() = local
        return copy(id = inner())
    }

    companion object {
        fun empty() = Order(0, seed = 0)
    }
}

interface Runner {
    fun go()
}

fun interface Task {
    fun run()
}

enum class Mode(val code: Int) {
    ON(1),
    OFF(0);

    fun flip() = if (this == ON) OFF else ON
}

object Registry {
    const val LIMIT = 10
}

typealias Orders = List<Order>

val top = 1

@Deprecated("x")
fun main() {
    println(top)
}
