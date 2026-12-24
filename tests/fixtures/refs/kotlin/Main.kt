// target in a comment
open class target

class Child : target()

fun caller() {
    val s = "target"
    target()
}
