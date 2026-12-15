#ifndef CHOPE_PYTHON_BRIDGE_H
#define CHOPE_PYTHON_BRIDGE_H

/// Démarre Python (bibliothèque standard dans `home`), ajoute `app_dir` et `packages_dir`
/// au chemin, puis importe `chope_ios`. Renvoie NULL si tout va bien, sinon un message
/// d'erreur à libérer avec free().
char *chope_python_start(const char *home, const char *app_dir, const char *packages_dir);

/// `chope_ios.call(request)` : une requête JSON, une réponse JSON (à libérer avec free()).
/// Utilisable depuis n'importe quel fil.
char *chope_python_call(const char *request);

#endif
