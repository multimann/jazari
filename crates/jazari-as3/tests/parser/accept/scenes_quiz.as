// A quiz frame: three answers, feedback, then the next scene.
stop();

var chosen:String = "";
var correct:String = "b";

answerA.addEventListener("click", pickA);
answerB.addEventListener("click", pickB);
answerC.addEventListener("click", pickC);

function pickA(evt:*):void { pick("a"); }
function pickB(evt:*):void { pick("b"); }
function pickC(evt:*):void { pick("c"); }

function pick(letter:String):void {
	chosen = letter;
	if (chosen == correct) {
		feedback_mc.gotoAndStop(2);
		nextBtn.visible = true;
	} else {
		feedback_mc.gotoAndStop(3);
	}
}

nextBtn.visible = false;
nextBtn.addEventListener("click", function (evt:*):void {
	if (currentFrame < totalFrames) {
		nextFrame();
	} else {
		MovieClip(root).gotoAndPlay(1, "Results");
	}
});

backToMenu.addEventListener(MouseEvent.CLICK, toMenu);
function toMenu(evt:MouseEvent):void
{
	MovieClip(this.root).gotoAndStop("menu", "Scene 1");
	this.parent["menu_mc"].play();
}
