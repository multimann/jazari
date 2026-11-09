// Snippet code written without semicolons: every line break ends a
// statement where the next token cannot continue it.
stop()
var level = 1
var name = "start"
level++
level--

startBtn.addEventListener(MouseEvent.CLICK, begin)
function begin(e:MouseEvent):void
{
	level = level
		+ 1
	var total = level *
		2
	gotoAndStop(total)
}

function early(flag:Boolean):int {
	if (flag) return 1
	return 2
}

var obj = {a: 1}
var arr = [1, 2]
trace(obj.a, arr[0])
if (level > 2) trace("high") else trace("low")
do level-- while (level > 0)

outer: while (true) {
	while (true) {
		break outer
	}
}

var x = 1
x
++level
/* a comment
   spanning lines */ trace(x)
var after = 5 /* same line */ ; trace(after)
