/* Wait here
   The playhead stops on this frame until a button is clicked.
*/
stop();

/* Next page
   Clicking the arrow moves to the following frame and stops there.

   How to use it:
   1. Put an instance named arrowNext on the stage.
   2. Change the frame number if the page lives elsewhere.
*/
arrowNext.addEventListener(MouseEvent.CLICK, goNextPage);

function goNextPage(event:MouseEvent):void
{
	gotoAndStop(12);
}

arrowBack.addEventListener("click", goBackPage);
function goBackPage(evt:*):void {
	prevFrame();
}

// Labels, scenes and the root timeline from a nested handler.
menuBtn.addEventListener(MouseEvent.CLICK, openMenu);
function openMenu(e:MouseEvent):void {
	MovieClip(this.root).gotoAndPlay(1, "Menu");
}

quizBtn.addEventListener(MouseEvent.CLICK, function (e:MouseEvent):void {
	gotoAndPlay("intro", "Quiz");
});

// A child clip with its own timeline.
door_mc.stop();
openBtn.addEventListener(MouseEvent.CLICK, openDoor);
function openDoor(e:Event):void
{
	door_mc.gotoAndPlay("open");
	fan_mc.gotoAndStop(3);
	Object(root).lamp_mc.play();
	MovieClip(parent).nextFrame();
}

replayBtn.addEventListener(MouseEvent.CLICK, replay)
function replay(e) {
	gotoAndPlay(currentFrame - 10)
	nextScene()
}
