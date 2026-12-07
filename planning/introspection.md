This file contains questions for introspection of this repo, the code, tools and ai setup within it.
These questions can be used to create tasks to optimise this repo and realign to it goals again.
Usefull for maintaince after a big release.

AI
Are there any stale memories?
Any gaps in documentation?

Tools
Are the tools up to date?
Do we have any gaps in our tooling?

Core
Is the project still aligned with its goals?
    How easy is it for designers to create games with it?
        Do we need more (feature) examples?
    How easy is it for Ai to create games with it?
        Do we need to make more reference/training data available?
Are there any major architectual issues that need to be tackled?
Are there any major performance issues that need to be tackled?
Are there any new updates to any libraries?
    Are there any blocking dependencies, or blocks lifted? E.g. new rapier version voor new bevy version.
Is is all still deterministic, for consistent online multiplayer and replay?
How wel does the architectual design separate "intent", "execution" and "result"?
How flexible is the core to let game designers create various game types?
What are currently the greatest instability issues? And how big of an issue are they?

Tests
Do we have any gaps in our tests?
Do we need any performance bench mark tests?

Features / Design
Are there any major features missing that would block creating certain games?
How good is the feature coverage for various 3D games types?
Are there any variables that should be configurable in the RON files that only have hard coded default values?

Other
Are done items in the backlog in the done section?
Are dependencies between backlog items clear?
Are there any gaps in the backlog?
